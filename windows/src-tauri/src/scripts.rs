/// JavaScript injected into browser tab WebViews.
/// Every script is strictly event-driven (zero idle polling / zero GPU animations).

pub const CHROME_UADATA_SCRIPT: &str = r#"
(function() {
  try {
    var uad = navigator.userAgentData;
    if (!uad || !Array.isArray(uad.brands)) return;
    function mapBrands(list) {
      if (!Array.isArray(list)) return list;
      var out = [];
      var hasChrome = false;
      for (var i = 0; i < list.length; i++) {
        var b = list[i];
        if (!b || !b.brand) continue;
        if (b.brand.indexOf('WebView') >= 0) continue;
        if (b.brand.indexOf('Microsoft Edge') >= 0) {
          if (!hasChrome) {
            out.push({ brand: 'Google Chrome', version: b.version });
            hasChrome = true;
          }
        } else {
          if (b.brand === 'Google Chrome') hasChrome = true;
          out.push({ brand: b.brand, version: b.version });
        }
      }
      return out;
    }
    var cleanBrands = Object.freeze(mapBrands(uad.brands));
    var origGetHigh = typeof uad.getHighEntropyValues === 'function' ? uad.getHighEntropyValues.bind(uad) : null;
    var origToJSON = typeof uad.toJSON === 'function' ? uad.toJSON.bind(uad) : null;
    var proxy = {
      get brands() { return cleanBrands; },
      get mobile() { return Boolean(uad.mobile); },
      get platform() { return uad.platform || 'Windows'; },
      getHighEntropyValues: function(hints) {
        if (!origGetHigh) return Promise.resolve({});
        return origGetHigh(hints).then(function(res) {
          if (!res || typeof res !== 'object') return res;
          var copy = Object.assign({}, res);
          if (Array.isArray(copy.brands)) copy.brands = mapBrands(copy.brands);
          if (Array.isArray(copy.fullVersionList)) copy.fullVersionList = mapBrands(copy.fullVersionList);
          return copy;
        });
      },
      toJSON: function() {
        var base = origToJSON ? origToJSON() : {};
        return Object.assign({}, base, {
          brands: cleanBrands,
          mobile: Boolean(uad.mobile),
          platform: uad.platform || 'Windows'
        });
      }
    };
    Object.defineProperty(navigator, 'userAgentData', {
      configurable: true,
      get: function() { return proxy; }
    });
  } catch (_) {}
})();
"#;

/// Build the SINGLE consolidated, zero-MutationObserver document-start script for MoonBrowser tabs:
/// - Chrome Client Hints brand cleanup (navigator.userAgentData)
/// - Sec-GPC (NO DNT, per privacy fingerprint minimization)
/// - Full WebRTC local + public IP protection (default ON; per-site allowlist; locked ON in Ghost Window)
/// - Deterministic session+site fingerprinting farbling (Canvas 2D/WebGL/OffscreenCanvas, AudioContext, WebGL readPixels + common Intel UHD 620 string, Font allowlist, iframe contentWindow propagation)
/// - Third-party storage access API blocking (requestStorageAccess / hasStorageAccess)
/// - Hyperlink ping= stripping, redirect unwrap, tracking param stripping, AMP-to-canonical redirect
/// - Two-shot cookie-banner auto-reject / hide (ZERO MutationObserver for Speedometer 3.1 speed!)
/// - Lightweight event-driven Password Manager, Video PiP, and hostname-gated Google/YouTube helpers
#[derive(Debug, Clone, Copy)]
pub struct ScriptExtras {
    pub block_popunders: bool,
    pub youtube_adblock: bool,
    pub video_pip: bool,
    pub password_autofill: bool,
    pub cinema_dimmer: bool,
    pub audio_boost: bool,
    pub json_formatter: bool,
}

impl Default for ScriptExtras {
    fn default() -> Self {
        Self {
            block_popunders: true,
            youtube_adblock: true,
            video_pip: true,
            password_autofill: true,
            cinema_dimmer: false,
            audio_boost: false,
            json_formatter: false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_document_start_script(
    session_seed: u32,
    is_ghost: bool,
    fp_enabled: bool,
    block_3p_storage: bool,
    cookie_banner_enabled: bool,
    strip_params: bool,
    redirect_amp: bool,
    disabled_domains: &[String],
    webrtc_allowed_domains: &[String],
) -> String {
    build_document_start_script_with_extras(
        session_seed,
        is_ghost,
        fp_enabled,
        block_3p_storage,
        cookie_banner_enabled,
        strip_params,
        redirect_amp,
        disabled_domains,
        webrtc_allowed_domains,
        ScriptExtras::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_document_start_script_with_extras(
    session_seed: u32,
    is_ghost: bool,
    fp_enabled: bool,
    block_3p_storage: bool,
    cookie_banner_enabled: bool,
    strip_params: bool,
    redirect_amp: bool,
    disabled_domains: &[String],
    webrtc_allowed_domains: &[String],
    extras: ScriptExtras,
) -> String {
    let disabled_json = serde_json::to_string(disabled_domains).unwrap_or_else(|_| "[]".to_string());
    let webrtc_json =
        serde_json::to_string(webrtc_allowed_domains).unwrap_or_else(|_| "[]".to_string());

    let core = format!(
        r#"(function() {{
  // Markers are non-enumerable so pages cannot list them (a listed marker reveals the browser)
  function hideMark(o, k) {{
    try {{ Object.defineProperty(o, k, {{ value: true, enumerable: false, configurable: true, writable: true }}); }} catch (_) {{}}
  }}
  if (window.__moonDocInit) return;
  hideMark(window, '__moonDocInit');

  // Typed-input flag for the memory saver: set only by real keystrokes (trusted events), so a
  // tab where the user typed something is never put to sleep and loses nothing.
  if (window.top === window) {{
    try {{
      var moonTyped = false;
      Object.defineProperty(window, '__moonTyped', {{ get: function() {{ return moonTyped; }}, enumerable: false, configurable: false }});
      window.addEventListener('input', function(e) {{ if (e.isTrusted) moonTyped = true; }}, true);
    }} catch (_) {{}}
  }}

  var SESSION_SEED = {session_seed};
  var IS_GHOST = {is_ghost};
  var FP_ON = {fp_on};
  var BLOCK_3P = {block_3p};
  var COOKIE_ON = {cookie_on};
  var STRIP_ON = {strip_on};
  var AMP_ON = {amp_on};
  var DISABLED_HOSTS = {disabled_json};
  var WEBRTC_ALLOWED = {webrtc_json};

  // Human-verification pages get real values from the fingerprint defenses (those defenses
  // cannot reach background workers, and the mismatch makes the check loop forever).
  // Only two signals count, neither settable by page scripts: a frame on a known verification
  // host, or a top-level page the SERVER returned as a challenge (403/429/503), read through
  // getters captured before any page script runs. Never in Ghost windows. Network privacy
  // (GPC, WebRTC guard, storage blocking, ad/tracker blocking) always stays on.
  var navEntries = null, statusGet = null;
  try {{
    navEntries = performance.getEntriesByType.bind(performance);
    var rsDesc = window.PerformanceResourceTiming && Object.getOwnPropertyDescriptor(PerformanceResourceTiming.prototype, 'responseStatus');
    statusGet = rsDesc && rsDesc.get;
  }} catch (_) {{}}
  var IS_TOP = (function() {{ try {{ return window.top === window; }} catch (_) {{ return false; }} }})();
  function challengeStatus() {{
    try {{
      if (!IS_TOP || !navEntries || !statusGet) return false;
      var nav = navEntries('navigation')[0];
      var st = nav ? statusGet.call(nav) : 0;
      return st === 403 || st === 429 || st === 503;
    }} catch (_) {{ return false; }}
  }}
  var VERIFY = !IS_GHOST && (function() {{
    try {{
      var vh = (location.hostname || '').toLowerCase();
      if (vh === 'challenges.cloudflare.com' || vh === 'hcaptcha.com' || vh.endsWith('.hcaptcha.com') ||
          vh === 'recaptcha.net' || vh === 'www.recaptcha.net' ||
          (vh === 'www.google.com' && location.pathname.indexOf('/recaptcha') === 0)) return true;
    }} catch (_) {{}}
    return challengeStatus();
  }})();
  // Re-checked when a defense runs: the response status may not be known yet at script start
  var verifySeen = VERIFY;
  function verifyNow() {{
    if (IS_GHOST) return false;
    if (!verifySeen && !IS_GHOST && challengeStatus()) verifySeen = true;
    return verifySeen;
  }}

  function getSiteHost(win) {{
    try {{
      var th = win.top && win.top.location && win.top.location.hostname;
      if (th) return th.toLowerCase();
    }} catch (_) {{}}
    try {{
      if (win.location && win.location.hostname) return win.location.hostname.toLowerCase();
    }} catch (_) {{}}
    return 'local';
  }}

  function hostInList(host, list) {{
    if (!host || !list || !list.length) return false;
    for (var i = 0; i < list.length; i++) {{
      var d = list[i];
      if (host === d || host.endsWith('.' + d)) return true;
    }}
    return false;
  }}

  function postMsg(obj) {{
    try {{
      var s = JSON.stringify(obj);
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {{
        window.chrome.webview.postMessage(s);
      }} else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) {{
        window.webkit.messageHandlers.moon.postMessage(s);
      }}
    }} catch (_) {{}}
  }}

  function mapUaBrands(list) {{
    if (!Array.isArray(list)) return list;
    var out = [], hasChrome = false;
    for (var i = 0; i < list.length; i++) {{
      var b = list[i];
      if (!b || !b.brand) continue;
      if (b.brand.indexOf('WebView') >= 0) continue;
      if (b.brand.indexOf('Microsoft Edge') >= 0) {{
        if (!hasChrome) {{ out.push({{ brand: 'Google Chrome', version: b.version }}); hasChrome = true; }}
      }} else {{
        if (b.brand === 'Google Chrome') hasChrome = true;
        out.push({{ brand: b.brand, version: b.version }});
      }}
    }}
    return out;
  }}

  // 0. Clean navigator.userAgentData brands (strip Edge/WebView tokens)
  function patchUaData(win) {{
    try {{
      var uad = win.navigator && win.navigator.userAgentData;
      if (!uad || !Array.isArray(uad.brands)) return;
      // The engine already reports a clean brand list (set natively for pages AND workers);
      // only patch as a fallback, since a patched object differs from the one workers see
      var needs = false;
      for (var bi = 0; bi < uad.brands.length; bi++) {{
        var bn = (uad.brands[bi] && uad.brands[bi].brand) || '';
        if (bn.indexOf('Edge') >= 0 || bn.indexOf('WebView') >= 0) needs = true;
      }}
      if (!needs) return;
      var cleanBrands = Object.freeze(mapUaBrands(uad.brands));
      var origGetHigh = typeof uad.getHighEntropyValues === 'function' ? uad.getHighEntropyValues.bind(uad) : null;
      var origToJSON = typeof uad.toJSON === 'function' ? uad.toJSON.bind(uad) : null;
      var proxy = {{
        get brands() {{ return cleanBrands; }},
        get mobile() {{ return Boolean(uad.mobile); }},
        get platform() {{ return uad.platform || 'Windows'; }},
        getHighEntropyValues: function(hints) {{
          if (!origGetHigh) return Promise.resolve({{}});
          return origGetHigh(hints).then(function(res) {{
            if (!res || typeof res !== 'object') return res;
            var copy = Object.assign({{}}, res);
            if (Array.isArray(copy.brands)) copy.brands = mapUaBrands(copy.brands);
            if (Array.isArray(copy.fullVersionList)) copy.fullVersionList = mapUaBrands(copy.fullVersionList);
            return copy;
          }});
        }},
        toJSON: function() {{
          var base = origToJSON ? origToJSON() : {{}};
          return Object.assign({{}}, base, {{ brands: cleanBrands, mobile: Boolean(uad.mobile), platform: uad.platform || 'Windows' }});
        }}
      }};
      Object.defineProperty(win.navigator, 'userAgentData', {{ configurable: true, get: function() {{ return proxy; }} }});
    }} catch (_) {{}}
  }}

  function sanitizeRtcConfig(cfg) {{
    var out = cfg && typeof cfg === 'object' ? Object.assign({{}}, cfg) : {{}};
    out.iceTransportPolicy = 'relay';
    out.iceCandidatePoolSize = 0;
    if (IS_GHOST) {{
      out.iceServers = [];
      return out;
    }}
    if (Array.isArray(out.iceServers)) {{
      var kept = [];
      for (var i = 0; i < out.iceServers.length; i++) {{
        var srv = out.iceServers[i];
        if (!srv) continue;
        var urls = Array.isArray(srv.urls) ? srv.urls : (srv.urls ? [srv.urls] : (srv.url ? [srv.url] : []));
        var turnOnly = [];
        for (var j = 0; j < urls.length; j++) {{
          if (typeof urls[j] === 'string' && /^turns?:/i.test(urls[j].trim())) turnOnly.push(urls[j]);
        }}
        if (turnOnly.length > 0) kept.push(Object.assign({{}}, srv, {{ urls: turnOnly }}));
      }}
      out.iceServers = kept;
    }} else {{
      out.iceServers = [];
    }}
    return out;
  }}
  function shouldDropRtcCandidate(candStr) {{
    if (!candStr) return false;
    if (IS_GHOST) return true;
    return candStr.indexOf('typ relay') < 0;
  }}
  function sanitizeRtcSdp(sdp) {{
    if (typeof sdp !== 'string' || !sdp) return sdp;
    return sdp.split(/\r?\n/).filter(function(line) {{
      if (line.indexOf('a=candidate:') === 0) {{
        return !IS_GHOST && line.indexOf('typ relay') >= 0;
      }}
      return true;
    }}).map(function(line) {{
      if (line.indexOf('c=IN IP4 ') === 0) return 'c=IN IP4 0.0.0.0';
      if (line.indexOf('c=IN IP6 ') === 0) return 'c=IN IP6 ::';
      return line;
    }}).join('\r\n');
  }}
  function sanitizeRtcDesc(win, desc) {{
    if (!desc || typeof desc.sdp !== 'string') return desc;
    var clean = sanitizeRtcSdp(desc.sdp);
    if (clean === desc.sdp) return desc;
    try {{ return new win.RTCSessionDescription({{ type: desc.type, sdp: clean }}); }}
    catch (_) {{ return {{ type: desc.type, sdp: clean }}; }}
  }}
  function wrapRtcCtorInWin(win, propName) {{
    var OrigRTC = win[propName];
    if (!OrigRTC || OrigRTC.__moonWrapped) return;
    var proto = OrigRTC.prototype;
    if (proto && !proto.__moonPatched) {{
      hideMark(proto, '__moonPatched');
      var oAdd = proto.addEventListener;
      if (oAdd) {{
        proto.addEventListener = function(type, listener, opts) {{
          if (type === 'icecandidate' && typeof listener === 'function') {{
            var wrapped = function(ev) {{
              if (ev && ev.candidate && shouldDropRtcCandidate(ev.candidate.candidate)) return;
              return listener.call(this, ev);
            }};
            return oAdd.call(this, type, wrapped, opts);
          }}
          return oAdd.call(this, type, listener, opts);
        }};
      }}
      var oIceDesc = Object.getOwnPropertyDescriptor(proto, 'onicecandidate');
      if (oIceDesc && oIceDesc.set) {{
        Object.defineProperty(proto, 'onicecandidate', {{
          configurable: true,
          get: oIceDesc.get,
          set: function(fn) {{
            if (typeof fn !== 'function') return oIceDesc.set.call(this, fn);
            return oIceDesc.set.call(this, function(ev) {{
              if (ev && ev.candidate && shouldDropRtcCandidate(ev.candidate.candidate)) return;
              return fn.call(this, ev);
            }});
          }}
        }});
      }}
      if (proto.setConfiguration) {{
        var oSetCfg = proto.setConfiguration;
        proto.setConfiguration = function(c) {{ return oSetCfg.call(this, sanitizeRtcConfig(c)); }};
      }}
      ['createOffer', 'createAnswer'].forEach(function(m) {{
        var om = proto[m];
        if (typeof om === 'function') {{
          proto[m] = function() {{
            var p = om.apply(this, arguments);
            return (p && typeof p.then === 'function') ? p.then(function(d) {{ return sanitizeRtcDesc(win, d); }}) : p;
          }};
        }}
      }});
      ['localDescription', 'currentLocalDescription', 'pendingLocalDescription'].forEach(function(prop) {{
        var d = Object.getOwnPropertyDescriptor(proto, prop);
        if (d && d.get) {{
          Object.defineProperty(proto, prop, {{
            configurable: true,
            get: function() {{ return sanitizeRtcDesc(win, d.get.call(this)); }}
          }});
        }}
      }});
    }}
    var WrappedRTC = function RTCPeerConnection(cfg, constraints) {{
      var safeCfg = sanitizeRtcConfig(cfg);
      return arguments.length > 1 ? new OrigRTC(safeCfg, constraints) : new OrigRTC(safeCfg);
    }};
    WrappedRTC.prototype = OrigRTC.prototype;
    try {{ Object.setPrototypeOf(WrappedRTC, OrigRTC); }} catch (_) {{}}
    hideMark(WrappedRTC, '__moonWrapped');
    try {{
      Object.defineProperty(win, propName, {{ configurable: true, writable: true, value: WrappedRTC }});
    }} catch (_) {{}}
  }}

  var GENERIC_FONTS = {{
    'serif': 1, 'sans-serif': 1, 'monospace': 1, 'cursive': 1, 'fantasy': 1,
    'system-ui': 1, 'ui-serif': 1, 'ui-sans-serif': 1, 'ui-monospace': 1, 'ui-rounded': 1,
    'emoji': 1, 'math': 1, 'fangsong': 1, 'inherit': 1, 'initial': 1, 'unset': 1, 'revert': 1
  }};

  function protectWindow(win) {{
    if (!win || win.__moonWinProtected) return;
    try {{ void win.document; }} catch (_) {{ return; }}
    hideMark(win, '__moonWinProtected');

    patchUaData(win);

    var siteHost = getSiteHost(win);
    var siteDisabled = !IS_GHOST && hostInList(siteHost, DISABLED_HOSTS);
    var webrtcAllowed = !IS_GHOST && (siteDisabled || hostInList(siteHost, WEBRTC_ALLOWED));

    // 1. Global Privacy Control ONLY (DNT intentionally omitted to avoid fingerprint entropy)
    if (!siteDisabled) {{
      try {{
        Object.defineProperty(win.navigator, 'globalPrivacyControl', {{
          configurable: true,
          get: function() {{ return true; }}
        }});
      }} catch (_) {{}}
    }}

    // 2. Third-party unpartitioned Storage Access API blocking
    if (BLOCK_3P && !siteDisabled) {{
      try {{
        var DocProto = win.Document && win.Document.prototype;
        if (DocProto) {{
          DocProto.hasStorageAccess = function() {{ return Promise.resolve(false); }};
          DocProto.requestStorageAccess = function() {{
            return Promise.reject(new win.DOMException('Storage access blocked by Moon Shield', 'NotAllowedError'));
          }};
          if ('requestStorageAccessFor' in DocProto) {{
            DocProto.requestStorageAccessFor = function() {{
              return Promise.reject(new win.DOMException('Storage access blocked by Moon Shield', 'NotAllowedError'));
            }};
          }}
        }}
      }} catch (_) {{}}
    }}

    // 3. Full WebRTC IP Leak Guard (blocks BOTH local AND public IP leaks by default; 100% locked in Ghost Window)
    if (!webrtcAllowed) {{
      try {{
        wrapRtcCtorInWin(win, 'RTCPeerConnection');
        wrapRtcCtorInWin(win, 'webkitRTCPeerConnection');
      }} catch (_) {{}}
    }}

    // 4. Deterministic Session+Site Fingerprinting Farbling (lazy, zero hot-path overhead)
    if (FP_ON && !siteDisabled && !verifyNow()) {{
      var h = SESSION_SEED >>> 0;
      for (var i = 0; i < siteHost.length; i++) {{
        h = Math.imul(h ^ siteHost.charCodeAt(i), 2654435761) >>> 0;
      }}
      function nextRand(salt) {{
        var t = (h ^ Math.imul(salt | 0, 0x9e3779b9)) >>> 0;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
      }}

      var reportedFp = Object.create(null);
      function noteFp(api) {{
        if (reportedFp[api]) return;
        reportedFp[api] = true;
        postMsg({{ type: 'moon_fp_blocked', api: api }});
      }}

      // hardwareConcurrency / deviceMemory stay native: workers cannot be patched, and a
      // page-vs-worker mismatch is exactly what bot checks look for

      // Empty plugins array
      try {{
        if (win.PluginArray) {{
          var emptyPlugins = Object.create(win.PluginArray.prototype);
          Object.defineProperty(emptyPlugins, 'length', {{ value: 0 }});
          emptyPlugins.item = function() {{ return null; }};
          emptyPlugins.namedItem = function() {{ return null; }};
          emptyPlugins.refresh = function() {{}};
          Object.defineProperty(win.navigator, 'plugins', {{ configurable: true, get: function() {{ noteFp('plugins'); return emptyPlugins; }} }});
        }}
      }} catch (_) {{}}

      // Helper: farble non-transparent pixels (alpha > 0) deterministically per session+site
      function farblePixels(data, tag) {{
        if (!data || data.length < 4) return 0;
        var nPix = data.length >> 2;
        var stride = Math.max(1, Math.floor(nPix / 192));
        var touched = 0;
        for (var p = (h % stride); p < nPix && touched < 24; p += stride) {{
          var idx = p << 2;
          if (data[idx + 3] > 0) {{
            var ch = ((h + p + tag) % 3);
            var v = data[idx + ch];
            var delta = nextRand(p + tag) > 0.5 ? 1 : -1;
            if (v === 0) delta = 1;
            else if (v === 255) delta = -1;
            data[idx + ch] = v + delta;
            touched++;
          }}
        }}
        if (touched === 0) {{
          var limit = Math.min(nPix, 8192);
          for (var q = 0; q < limit && touched < 8; q++) {{
            var qi = q << 2;
            if (data[qi + 3] > 0) {{
              var v2 = data[qi];
              data[qi] = v2 === 255 ? 254 : (v2 === 0 ? 1 : v2 + (nextRand(q + tag) > 0.5 ? 1 : -1));
              touched++;
            }}
          }}
        }}
        return touched;
      }}

      // Tiny (<64 px) or single-solid-color ImageData reads carry 0 bits of fingerprinting entropy
      // (used by capability probes like 1x1 fillRect checks and web app color pickers).
      function isFingerprintablePixels(data) {{
        if (!data || data.length < 256) return false;
        var nPix = data.length >> 2;
        var stride = Math.max(1, Math.floor(nPix / 64));
        var r0 = -1, g0 = -1, b0 = -1, a0 = -1;
        for (var p = 0; p < nPix; p += stride) {{
          var idx = p << 2;
          var a = data[idx + 3];
          if (a === 0) continue;
          var r = data[idx], g = data[idx + 1], b = data[idx + 2];
          if (r0 === -1) {{ r0 = r; g0 = g; b0 = b; a0 = a; }}
          else if (r !== r0 || g !== g0 || b !== b0 || a !== a0) return true;
        }}
        return false;
      }}

      // Canvas 2D + WebGL Canvas + OffscreenCanvas farbling
      try {{
        var C2D = win.CanvasRenderingContext2D && win.CanvasRenderingContext2D.prototype;
        var origGetImageData = C2D && C2D.getImageData;
        if (C2D && origGetImageData) {{
          C2D.getImageData = function(sx, sy, sw, sh) {{
            var img = origGetImageData.apply(this, arguments);
            if (img && img.data && isFingerprintablePixels(img.data)) {{
              noteFp('canvas');
              farblePixels(img.data, 17);
            }}
            return img;
          }};
        }}

        function farbleCanvasClone(canvas) {{
          try {{
            var w = canvas.width | 0, ch = canvas.height | 0;
            if (w <= 0 || ch <= 0 || w * ch > 2500000) return canvas;
            var clone = win.document.createElement('canvas');
            clone.width = w; clone.height = ch;
            var cctx = clone.getContext('2d');
            if (!cctx) return canvas;
            cctx.drawImage(canvas, 0, 0);
            var img = origGetImageData.call(cctx, 0, 0, w, ch);
            if (img && img.data && farblePixels(img.data, 91) > 0) {{
              cctx.putImageData(img, 0, 0);
              return clone;
            }}
            return canvas;
          }} catch (_) {{ return canvas; }}
        }}

        var HCE = win.HTMLCanvasElement && win.HTMLCanvasElement.prototype;
        if (HCE) {{
          var origToDataURL = HCE.toDataURL;
          HCE.toDataURL = function() {{
            noteFp('canvas');
            var target = farbleCanvasClone(this);
            return origToDataURL.apply(target, arguments);
          }};
          var origToBlob = HCE.toBlob;
          HCE.toBlob = function() {{
            noteFp('canvas');
            var target = farbleCanvasClone(this);
            return origToBlob.apply(target, arguments);
          }};
        }}

        if (win.OffscreenCanvasRenderingContext2D && win.OffscreenCanvasRenderingContext2D.prototype.getImageData) {{
          var oOffGID = win.OffscreenCanvasRenderingContext2D.prototype.getImageData;
          win.OffscreenCanvasRenderingContext2D.prototype.getImageData = function() {{
            var img = oOffGID.apply(this, arguments);
            if (img && img.data && isFingerprintablePixels(img.data)) {{
              noteFp('canvas');
              farblePixels(img.data, 29);
            }}
            return img;
          }};
        }}
        if (win.OffscreenCanvas && win.OffscreenCanvas.prototype.convertToBlob) {{
          var oConvBlob = win.OffscreenCanvas.prototype.convertToBlob;
          win.OffscreenCanvas.prototype.convertToBlob = function() {{
            noteFp('canvas');
            try {{
              var w = this.width | 0, ch = this.height | 0;
              if (w > 0 && ch > 0 && w * ch <= 2500000) {{
                var tmp = new win.OffscreenCanvas(w, ch);
                var tc = tmp.getContext('2d');
                if (tc) {{
                  tc.drawImage(this, 0, 0);
                  var img = tc.getImageData(0, 0, w, ch);
                  if (img && img.data && farblePixels(img.data, 103) > 0) {{
                    tc.putImageData(img, 0, 0);
                    return oConvBlob.apply(tmp, arguments);
                  }}
                }}
              }}
            }} catch (_) {{}}
            return oConvBlob.apply(this, arguments);
          }};
        }}
      }} catch (_) {{}}

      // WebGL: report the most common real Intel UHD 620 desktop string + farble readPixels per session+site
      try {{
        var patchGl = function(proto) {{
          if (!proto || proto.__moonGlPatched) return;
          hideMark(proto, '__moonGlPatched');
          var origGetParam = proto.getParameter;
          if (origGetParam) {{
            proto.getParameter = function(pname) {{
              if (pname === 37445) {{ noteFp('webgl'); return 'Google Inc. (Intel)'; }}
              if (pname === 37446) {{ noteFp('webgl'); return 'ANGLE (Intel, Intel(R) UHD Graphics 620 Direct3D11 vs_5_0 ps_5_0, D3D11)'; }}
              return origGetParam.apply(this, arguments);
            }};
          }}
          var origReadPixels = proto.readPixels;
          if (origReadPixels) {{
            proto.readPixels = function(x, y, width, height, format, type, pixels) {{
              var r = origReadPixels.apply(this, arguments);
              try {{
                if (pixels && pixels.length >= 4) {{
                  noteFp('webgl');
                  if (pixels instanceof win.Uint8Array || pixels instanceof win.Uint8ClampedArray) {{
                    farblePixels(pixels, 311);
                  }} else if (pixels instanceof win.Float32Array) {{
                    var step = Math.max(4, Math.floor(pixels.length / 24) & ~3);
                    for (var p = 0; p < pixels.length; p += step) {{
                      pixels[p] += (nextRand(p + 313) - 0.5) * 1e-4;
                    }}
                  }}
                }}
              }} catch (_) {{}}
              return r;
            }};
          }}
        }};
        patchGl(win.WebGLRenderingContext && win.WebGLRenderingContext.prototype);
        patchGl(win.WebGL2RenderingContext && win.WebGL2RenderingContext.prototype);
      }} catch (_) {{}}

      // AudioContext farbling (full-buffer deterministic noise covering 4500..5000 fingerprint slices)
      try {{
        function audioDelta(sampleIdx, tag) {{
          var r = nextRand(sampleIdx + tag) - 0.5;
          var d = r * 2e-6;
          if (Math.abs(d) < 1.5e-7) d = d >= 0 ? 2.5e-7 : -2.5e-7;
          return d;
        }}
        function farbleFloatArray(arr, offset, tag) {{
          if (!arr || !arr.length || arr.__moonFarbled) return;
          var phase = (h % 13);
          for (var k = 0; k < arr.length; k++) {{
            var absIdx = offset + k;
            if ((absIdx % 13) === phase) {{
              arr[k] += audioDelta(absIdx, tag);
            }}
          }}
          try {{ Object.defineProperty(arr, '__moonFarbled', {{ value: true }}); }} catch (_) {{}}
        }}
        if (win.AudioBuffer && win.AudioBuffer.prototype) {{
          var origGCD = win.AudioBuffer.prototype.getChannelData;
          if (origGCD) {{
            win.AudioBuffer.prototype.getChannelData = function() {{
              var data = origGCD.apply(this, arguments);
              if (data && data.length > 0 && !data.__moonFarbled) {{
                noteFp('audio');
                farbleFloatArray(data, 0, 503);
              }}
              return data;
            }};
          }}
          var origCFC = win.AudioBuffer.prototype.copyFromChannel;
          if (origCFC) {{
            win.AudioBuffer.prototype.copyFromChannel = function(dest, channelNumber, startInChannel) {{
              var r = origCFC.apply(this, arguments);
              if (dest && dest.length > 0) {{
                noteFp('audio');
                var off = startInChannel | 0;
                var phase = (h % 13);
                for (var k = 0; k < dest.length; k++) {{
                  var absIdx = off + k;
                  if ((absIdx % 13) === phase) dest[k] += audioDelta(absIdx, 503);
                }}
              }}
              return r;
            }};
          }}
        }}
        var patchOffline = function(Ctor) {{
          if (!Ctor || !Ctor.prototype || Ctor.prototype.__moonAudPatched) return;
          hideMark(Ctor.prototype, '__moonAudPatched');
          var oSR = Ctor.prototype.startRendering;
          if (oSR) {{
            Ctor.prototype.startRendering = function() {{
              var p = oSR.apply(this, arguments);
              if (p && typeof p.then === 'function') {{
                return p.then(function(buf) {{
                  try {{ if (buf && buf.numberOfChannels > 0) buf.getChannelData(0); }} catch (_) {{}}
                  return buf;
                }});
              }}
              return p;
            }};
          }}
        }};
        patchOffline(win.OfflineAudioContext);
        patchOffline(win.webkitOfflineAudioContext);
        if (win.AnalyserNode && win.AnalyserNode.prototype) {{
          ['getFloatFrequencyData', 'getFloatTimeDomainData'].forEach(function(m, mi) {{
            var om = win.AnalyserNode.prototype[m];
            if (om) {{
              win.AnalyserNode.prototype[m] = function(arr) {{
                var r = om.apply(this, arguments);
                if (arr && arr.length > 0) {{
                  noteFp('audio');
                  for (var k = 0; k < arr.length; k += 17) arr[k] += (nextRand(k + 701 + mi) - 0.5) * 1e-4;
                }}
                return r;
              }};
            }}
          }});
          ['getByteFrequencyData', 'getByteTimeDomainData'].forEach(function(m, mi) {{
            var om = win.AnalyserNode.prototype[m];
            if (om) {{
              win.AnalyserNode.prototype[m] = function(arr) {{
                var r = om.apply(this, arguments);
                if (arr && arr.length > 0) {{
                  noteFp('audio');
                  for (var k = 0; k < arr.length; k += 31) {{
                    var v = arr[k];
                    if (v > 0 && v < 255) arr[k] = v + (nextRand(k + 733 + mi) > 0.5 ? 1 : -1);
                  }}
                }}
                return r;
              }};
            }}
          }});
        }}
      }} catch (_) {{}}

      // Font Enumeration Defense (zero hot-path overhead: preserves CSS stylesheets & loaded @font-face web fonts, blocks local system font probes)
      try {{
        var isLoadedWebFont = function(familyLower) {{
          try {{
            var fonts = win.document && win.document.fonts;
            if (!fonts || !fonts.size) return false;
            var found = false;
            fonts.forEach(function(f) {{
              if (found) return;
              var fn = (f.family || '').replace(/^['"]+|['"]+$/g, '').trim().toLowerCase();
              if (fn === familyLower) found = true;
            }});
            return found;
          }} catch (_) {{ return false; }}
        }};

        var sanitizeFontFamilyValue = function(raw) {{
          if (typeof raw !== 'string' || !raw || verifyNow()) return raw;
          var parts = raw.split(',');
          var kept = [];
          var strippedAny = false;
          for (var i = 0; i < parts.length; i++) {{
            var p = parts[i].trim();
            if (!p) continue;
            var clean = p.replace(/^['"]+|['"]+$/g, '').trim().toLowerCase();
            if (GENERIC_FONTS[clean] || isLoadedWebFont(clean)) {{
              kept.push(p);
            }} else {{
              strippedAny = true;
            }}
          }}
          if (!strippedAny) return raw;
          noteFp('fonts');
          return kept.length ? kept.join(', ') : 'sans-serif';
        }};

        var patchStyleProto = function(CssProto) {{
          if (!CssProto || CssProto.__moonFontPatched) return;
          hideMark(CssProto, '__moonFontPatched');
          var oSetProp = CssProto.setProperty;
          var oGetProp = CssProto.getPropertyValue;
          if (oSetProp) {{
            var ffDesc = Object.getOwnPropertyDescriptor(CssProto, 'fontFamily');
            var ffGet = (ffDesc && ffDesc.get) ? ffDesc.get : (oGetProp ? function() {{ return oGetProp.call(this, 'font-family'); }} : undefined);
            var ffSet = (ffDesc && ffDesc.set)
              ? function(v) {{ return ffDesc.set.call(this, sanitizeFontFamilyValue(v)); }}
              : function(v) {{ return oSetProp.call(this, 'font-family', sanitizeFontFamilyValue(v)); }};
            try {{
              Object.defineProperty(CssProto, 'fontFamily', {{ configurable: true, get: ffGet, set: ffSet }});
            }} catch (_) {{}}
          }}
        }};
        patchStyleProto(win.CSSStyleProperties && win.CSSStyleProperties.prototype);
        patchStyleProto(win.CSSStyleDeclaration && win.CSSStyleDeclaration.prototype);

        var C2DP = win.CanvasRenderingContext2D && win.CanvasRenderingContext2D.prototype;
        if (C2DP) {{
          var cFontDesc = Object.getOwnPropertyDescriptor(C2DP, 'font');
          if (cFontDesc && cFontDesc.set) {{
            Object.defineProperty(C2DP, 'font', {{
              configurable: true,
              get: cFontDesc.get,
              set: function(v) {{
                if (typeof v === 'string') {{
                  var m = v.match(/^(.*?\b\d+(?:\.\d+)?(?:px|pt|em|rem|%|ex|ch|vw|vh)(?:\s*\/\s*[\w.%]+)?\s+)(.+)$/i);
                  if (m) {{
                    var safeFam = sanitizeFontFamilyValue(m[2]);
                    if (safeFam !== m[2]) return cFontDesc.set.call(this, m[1] + safeFam);
                  }}
                }}
                return cFontDesc.set.call(this, v);
              }}
            }});
          }}
        }}

        if (win.FontFaceSet && win.FontFaceSet.prototype && win.FontFaceSet.prototype.check) {{
          var oFFCheck = win.FontFaceSet.prototype.check;
          win.FontFaceSet.prototype.check = function(fontSpec, text) {{
            try {{
              if (verifyNow()) return oFFCheck.apply(this, arguments);
              var m = typeof fontSpec === 'string' && fontSpec.match(/\b\d+(?:\.\d+)?(?:px|pt|em|rem|%)\s+(.+)$/i);
              if (m) {{
                var fam = m[1].split(',')[0].replace(/^['"]+|['"]+$/g, '').trim().toLowerCase();
                if (fam && !GENERIC_FONTS[fam] && !isLoadedWebFont(fam)) {{
                  noteFp('fonts');
                  return false;
                }}
              }}
            }} catch (_) {{}}
            return oFFCheck.apply(this, arguments);
          }};
        }}
      }} catch (_) {{}}
    }}

    // 4b. Ghost-ONLY Timezone (America/New_York) & Locale (en-US) alignment.
    // Normal windows are never touched. On Windows Ghost, WebView2 CDP overrides V8 ICU natively;
    // this aligns navigator.language(s) and acts as full DST-aware JS fallback if native TZ differs.
    if (IS_GHOST) {{
      try {{
        var GHOST_TZ = 'America/New_York';
        var GHOST_LOC = 'en-US';
        var GHOST_LANGS = Object.freeze(['en-US', 'en']);
        try {{
          if (win.navigator.language !== GHOST_LOC) {{
            Object.defineProperty(win.navigator, 'language', {{ configurable: true, get: function() {{ return GHOST_LOC; }} }});
          }}
          var curLangs = win.navigator.languages;
          if (!curLangs || curLangs.length !== 2 || curLangs[0] !== 'en-US' || curLangs[1] !== 'en') {{
            Object.defineProperty(win.navigator, 'languages', {{ configurable: true, get: function() {{ return GHOST_LANGS; }} }});
          }}
        }} catch (_) {{}}

        var OrigDTF = win.Intl && win.Intl.DateTimeFormat;
        var nativeRo = OrigDTF ? new OrigDTF().resolvedOptions() : null;
        var needTzPatch = !nativeRo || nativeRo.timeZone !== GHOST_TZ;
        var needLocPatch = !nativeRo || nativeRo.locale !== GHOST_LOC;

        if (OrigDTF && (needTzPatch || needLocPatch) && !OrigDTF.__moonTzWrapped) {{
          var nyPartsFmt = new OrigDTF(GHOST_LOC, {{
            timeZone: GHOST_TZ,
            year: 'numeric', month: '2-digit', day: '2-digit',
            hour: '2-digit', minute: '2-digit', second: '2-digit',
            hourCycle: 'h23'
          }});
          var nyTzNameFmt = new OrigDTF(GHOST_LOC, {{
            timeZone: GHOST_TZ,
            timeZoneName: 'long'
          }});
          var getNyParts = function(ms) {{
            var d = new win.Date(ms);
            var parts = nyPartsFmt.formatToParts(d);
            var m = {{}};
            for (var i = 0; i < parts.length; i++) m[parts[i].type] = parts[i].value;
            var y = +m.year, mo = +m.month, da = +m.day;
            var hr = +m.hour; if (hr === 24) hr = 0;
            var mi = +m.minute, se = +m.second;
            var asUtc = win.Date.UTC(y, mo - 1, da, hr, mi, se);
            var baseSec = Math.floor(ms / 1000) * 1000;
            var offsetMin = Math.round((baseSec - asUtc) / 60000);
            var tzName = offsetMin === 240 ? 'Eastern Daylight Time' : 'Eastern Standard Time';
            try {{
              var tp = nyTzNameFmt.formatToParts(d);
              for (var j = 0; j < tp.length; j++) {{
                if (tp[j].type === 'timeZoneName' && tp[j].value) {{ tzName = tp[j].value; break; }}
              }}
            }} catch (_) {{}}
            return {{ y: y, mo: mo, da: da, hr: hr, mi: mi, se: se, offsetMin: offsetMin, tzName: tzName }};
          }};

          var WrappedDTF = function DateTimeFormat(locales, options) {{
            var loc = (locales === undefined) ? GHOST_LOC : locales;
            var opts = (options && typeof options === 'object') ? Object.assign({{}}, options) : {{}};
            if (opts.timeZone === undefined) opts.timeZone = GHOST_TZ;
            return new OrigDTF(loc, opts);
          }};
          WrappedDTF.prototype = OrigDTF.prototype;
          if (OrigDTF.supportedLocalesOf) WrappedDTF.supportedLocalesOf = OrigDTF.supportedLocalesOf.bind(OrigDTF);
          try {{ Object.setPrototypeOf(WrappedDTF, OrigDTF); }} catch (_) {{}}
          hideMark(WrappedDTF, '__moonTzWrapped');
          try {{ Object.defineProperty(win.Intl, 'DateTimeFormat', {{ configurable: true, writable: true, value: WrappedDTF }}); }} catch (_) {{}}

          ['NumberFormat', 'Collator', 'PluralRules', 'RelativeTimeFormat', 'ListFormat', 'DisplayNames'].forEach(function(name) {{
            try {{
              var Orig = win.Intl[name];
              if (!Orig || Orig.__moonLocWrapped) return;
              var W = function(locales, options) {{
                var loc = (locales === undefined) ? GHOST_LOC : locales;
                return options === undefined ? new Orig(loc) : new Orig(loc, options);
              }};
              W.prototype = Orig.prototype;
              if (Orig.supportedLocalesOf) W.supportedLocalesOf = Orig.supportedLocalesOf.bind(Orig);
              try {{ Object.setPrototypeOf(W, Orig); }} catch (_) {{}}
              hideMark(W, '__moonLocWrapped');
              Object.defineProperty(win.Intl, name, {{ configurable: true, writable: true, value: W }});
            }} catch (_) {{}}
          }});

          if (needTzPatch && win.Date && win.Date.prototype && !win.Date.prototype.__moonTzPatched) {{
            var DPt = win.Date.prototype;
            hideMark(DPt, '__moonTzPatched');
            var DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
            var MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
            var pad2 = function(n) {{ return n < 10 ? '0' + n : '' + n; }};
            var pad4 = function(n) {{
              var s = '' + Math.abs(n);
              while (s.length < 4) s = '0' + s;
              return n < 0 ? '-' + s : s;
            }};
            var oGetTime = DPt.getTime;
            var oToLoc = DPt.toLocaleString;
            var oToLocDate = DPt.toLocaleDateString;
            var oToLocTime = DPt.toLocaleTimeString;

            DPt.getTimezoneOffset = function() {{
              var ms = oGetTime.call(this);
              if (isNaN(ms)) return NaN;
              return getNyParts(ms).offsetMin;
            }};
            DPt.toDateString = function() {{
              var ms = oGetTime.call(this);
              if (isNaN(ms)) return 'Invalid Date';
              var p = getNyParts(ms);
              var dow = new win.Date(win.Date.UTC(p.y, p.mo - 1, p.da)).getUTCDay();
              return DAYS[dow] + ' ' + MONTHS[p.mo - 1] + ' ' + pad2(p.da) + ' ' + pad4(p.y);
            }};
            DPt.toTimeString = function() {{
              var ms = oGetTime.call(this);
              if (isNaN(ms)) return 'Invalid Date';
              var p = getNyParts(ms);
              var sign = p.offsetMin <= 0 ? '+' : '-';
              var abs = Math.abs(p.offsetMin);
              var gmt = 'GMT' + sign + pad2(Math.floor(abs / 60)) + pad2(abs % 60);
              return pad2(p.hr) + ':' + pad2(p.mi) + ':' + pad2(p.se) + ' ' + gmt + ' (' + p.tzName + ')';
            }};
            DPt.toString = function() {{
              var ms = oGetTime.call(this);
              if (isNaN(ms)) return 'Invalid Date';
              return this.toDateString() + ' ' + this.toTimeString();
            }};
            var wrapLoc = function(origFn) {{
              return function(locales, options) {{
                var loc = (locales === undefined) ? GHOST_LOC : locales;
                var opts = (options && typeof options === 'object') ? Object.assign({{}}, options) : {{}};
                if (opts.timeZone === undefined) opts.timeZone = GHOST_TZ;
                return origFn.call(this, loc, opts);
              }};
            }};
            if (oToLoc) DPt.toLocaleString = wrapLoc(oToLoc);
            if (oToLocDate) DPt.toLocaleDateString = wrapLoc(oToLocDate);
            if (oToLocTime) DPt.toLocaleTimeString = wrapLoc(oToLocTime);
            DPt.getFullYear = function() {{ var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).y; }};
            DPt.getYear = function() {{ var ms = oGetTime.call(this); return isNaN(ms) ? NaN : (getNyParts(ms).y - 1900); }};
            DPt.getMonth = function() {{ var ms = oGetTime.call(this); return isNaN(ms) ? NaN : (getNyParts(ms).mo - 1); }};
            DPt.getDate = function() {{ var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).da; }};
            DPt.getDay = function() {{ var ms = oGetTime.call(this); if (isNaN(ms)) return NaN; var p = getNyParts(ms); return new win.Date(win.Date.UTC(p.y, p.mo - 1, p.da)).getUTCDay(); }};
            DPt.getHours = function() {{ var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).hr; }};
            DPt.getMinutes = function() {{ var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).mi; }};
          }}
        }}
      }} catch (_) {{}}
    }}

    // 5. Synchronous iframe prototype propagation (closes about:blank / srcdoc iframe bypasses!)
    // Skipped only on server-verified challenge pages (VERIFY is never set in Ghost): the hook
    // itself trips bot checks there. WebRTC stays limited natively by the engine flag.
    if (!VERIFY) try {{
      var IFP = win.HTMLIFrameElement && win.HTMLIFrameElement.prototype;
      if (IFP && !IFP.__moonIfPatched) {{
        hideMark(IFP, '__moonIfPatched');
        var cwDesc = Object.getOwnPropertyDescriptor(IFP, 'contentWindow');
        if (cwDesc && cwDesc.get) {{
          Object.defineProperty(IFP, 'contentWindow', {{
            configurable: true,
            get: function() {{
              var cw = cwDesc.get.call(this);
              if (cw) {{ try {{ if (!cw.__moonWinProtected) {{ protectWindow(cw); }} }} catch (_) {{}} }}
              return cw;
            }}
          }});
        }}
        var cdDesc = Object.getOwnPropertyDescriptor(IFP, 'contentDocument');
        if (cdDesc && cdDesc.get) {{
          Object.defineProperty(IFP, 'contentDocument', {{
            configurable: true,
            get: function() {{
              var cd = cdDesc.get.call(this);
              if (cd) {{ try {{ if (cd.defaultView && !cd.defaultView.__moonWinProtected) {{ protectWindow(cd.defaultView); }} }} catch (_) {{}} }}
              return cd;
            }}
          }});
        }}
      }}
    }} catch (_) {{}}
  }}

  protectWindow(window);

  // --- Main-frame-only lightweight helpers (zero MutationObservers on arbitrary sites!) ---
  if (window !== window.top) return;

  var topHost = (location.hostname || '').toLowerCase();
  var topDisabled = !IS_GHOST && hostInList(topHost, DISABLED_HOSTS);

  // Tracking Param Stripping & Redirect Link Unwrap + ping= Removal
  if (!topDisabled) {{
    var TRACK_SET = new Set([
      'utm_source','utm_medium','utm_campaign','utm_term','utm_content','utm_id','utm_cid',
      'fbclid','gclid','gclsrc','dclid','gbraid','wbraid','msclkid','yclid','ymclid',
      'mc_eid','mc_cid','igshid','igsh','si','spm','vero_id','hsctatracking','_hsenc',
      '_hsmi','mkt_tok','oly_enc_id','oly_anon_id','wickedid','twclid','ttclid','li_fat_id',
      'epik','s_kwcid','_ga','_gl','rb_clickid','s_cid','icid','ncid','cmpid','zanpid',
      'awc','cjevent','irclickid','ref_src','ref_url','srsltid'
    ]);
    function cleanUrlString(raw) {{
      try {{
        var u = new URL(raw, location.href);
        if (u.protocol !== 'http:' && u.protocol !== 'https:') return raw;
        var hl = u.hostname.toLowerCase();
        if ((hl.indexOf('.google.') >= 0 || hl.startsWith('google.')) && u.pathname === '/url') {{
          var t = u.searchParams.get('q') || u.searchParams.get('url');
          if (t && /^https?:\/\//i.test(t)) u = new URL(t);
        }} else if (hl === 'l.facebook.com' || hl === 'lm.facebook.com' || hl === 'l.instagram.com') {{
          var fb = u.searchParams.get('u');
          if (fb && /^https?:\/\//i.test(fb)) u = new URL(fb);
        }} else if ((hl === 'www.youtube.com' || hl === 'youtube.com') && u.pathname === '/redirect') {{
          var yt = u.searchParams.get('q');
          if (yt && /^https?:\/\//i.test(yt)) u = new URL(yt);
        }} else if (hl === 'out.reddit.com' || hl.endsWith('.safelinks.protection.outlook.com') || hl === 'slack-redir.net') {{
          var rd = u.searchParams.get('url');
          if (rd && /^https?:\/\//i.test(rd)) u = new URL(rd);
        }}
        if (STRIP_ON) {{
          var host2 = u.hostname.toLowerCase();
          var path2 = u.pathname.toLowerCase();
          var isAuth = host2.startsWith('accounts.') || host2.startsWith('login.') || host2.startsWith('auth.') || path2.indexOf('/oauth') >= 0 || path2.indexOf('/signin') >= 0;
          if (!isAuth) {{
            var del = [];
            u.searchParams.forEach(function(_v, k) {{
              var kl = k.toLowerCase();
              if (TRACK_SET.has(kl) || kl.startsWith('utm_') || kl.startsWith('hsa_') || kl.startsWith('pk_') || kl.startsWith('mtm_')) del.push(k);
            }});
            del.forEach(function(k) {{ u.searchParams.delete(k); }});
          }}
        }}
        return u.toString();
      }} catch (_) {{ return raw; }}
    }}
    document.addEventListener('click', function(e) {{
      var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
      if (!a) return;
      if (a.hasAttribute('ping')) a.removeAttribute('ping');
      var href = a.getAttribute('href');
      if (href && /^https?:\/\//i.test(href)) {{
        var cleaned = cleanUrlString(href);
        if (cleaned !== href) a.setAttribute('href', cleaned);
      }}
    }}, true);
    if (STRIP_ON) {{
      document.addEventListener('copy', function(e) {{
        try {{
          var sel = (window.getSelection ? window.getSelection().toString() : '').trim();
          if (sel && /^https?:\/\/\S+$/i.test(sel)) {{
            var cleaned = cleanUrlString(sel);
            if (cleaned !== sel && e.clipboardData) {{
              e.clipboardData.setData('text/plain', cleaned);
              e.preventDefault();
            }}
          }}
        }} catch (_) {{}}
      }}, true);
    }}
  }}

  // AMP-to-Canonical Auto-Redirect
  if (AMP_ON && !topDisabled) {{
    function checkAmpCanonical() {{
      try {{
        var html = document.documentElement;
        if (!html) return;
        var isAmp = html.hasAttribute('amp') || html.hasAttribute('\u26A1') || /\/amp(\/|$)/i.test(location.pathname);
        if (!isAmp) return;
        var link = document.querySelector('link[rel="canonical"]');
        if (!link || !link.href) return;
        var target = link.href;
        if (/^https:\/\//i.test(target) && target !== location.href && !/\/amp(\/|$)/i.test(new URL(target).pathname)) {{
          if (!sessionStorage.getItem('__moonAmpTried:' + target)) {{
            sessionStorage.setItem('__moonAmpTried:' + target, '1');
            location.replace(target);
          }}
        }}
      }} catch (_) {{}}
    }}
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', checkAmpCanonical, {{ once: true }});
    else checkAmpCanonical();
  }}

  // Cookie-Banner Auto-Reject / Hide (2-shot on DOMContentLoaded + 1.5s — ZERO MutationObserver!)
  if (COOKIE_ON && !topDisabled) {{
    var REJECT_SEL = '#onetrust-reject-all-handler,#CybotCookiebotDialogBodyButtonDecline,#didomi-notice-disagree-button,.qc-cmp2-summary-buttons button[mode="secondary"],.cky-btn-reject,.osano-cm-deny,.osano-cm-denyAll,button[data-testid="uc-deny-all-button"],button[data-testid="cookie-policy-manage-dialog-decline-button"],button#reject-all,button.reject-all,[aria-label="Reject all" i],[aria-label="Decline all" i],[aria-label="Necessary cookies only" i],[aria-label="Reject non-essential" i]';
    var BANNER_SEL = '#onetrust-banner-sdk,#CybotCookiebotDialog,#CybotCookiebotDialogBodyUnderlay,#didomi-host,#qc-cmp2-container,.osano-cm-window,#truste-consent-track,.fc-consent-root,#cookie-banner,#cookie-consent,.cookie-banner,.cookie-consent-banner,.cc-window';
    var cookieHandled = false;
    function handleCookieBanners() {{
      if (cookieHandled) return;
      try {{
        var btn = document.querySelector(REJECT_SEL);
        if (btn && btn.offsetParent !== null) {{
          try {{ btn.click(); }} catch (_) {{}}
          cookieHandled = true;
          postMsg({{ type: 'moon_cookie_banner_blocked' }});
          return;
        }}
        var el = document.querySelector(BANNER_SEL);
        if (el) {{
          el.style.setProperty('display', 'none', 'important');
          if (document.body && getComputedStyle(document.body).overflow === 'hidden') document.body.style.overflow = 'auto';
          if (document.documentElement && getComputedStyle(document.documentElement).overflow === 'hidden') document.documentElement.style.overflow = 'auto';
          cookieHandled = true;
          postMsg({{ type: 'moon_cookie_banner_blocked' }});
        }}
      }} catch (_) {{}}
    }}
    function scheduleCookieCheck() {{
      handleCookieBanners();
      if (!cookieHandled) setTimeout(handleCookieBanners, 1500);
    }}
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', scheduleCookieCheck, {{ once: true }});
    else scheduleCookieCheck();
  }}
}})();"#,
        session_seed = session_seed,
        is_ghost = if is_ghost { "true" } else { "false" },
        fp_on = if fp_enabled { "true" } else { "false" },
        block_3p = if block_3p_storage { "true" } else { "false" },
        cookie_on = if cookie_banner_enabled { "true" } else { "false" },
        strip_on = if strip_params { "true" } else { "false" },
        amp_on = if redirect_amp { "true" } else { "false" },
        disabled_json = disabled_json,
        webrtc_json = webrtc_json,
    );

    // Combine into ONE document-start script; subframes skip page-level helpers completely (huge Speedometer win!)
    let mut top_scripts = String::new();
    if extras.block_popunders {
        top_scripts.push_str(crate::popup_guard::POPUP_GUARD_SCRIPT);
        top_scripts.push('\n');
    }
    if !is_ghost && extras.password_autofill {
        top_scripts.push_str(PASSWORD_MANAGER_SCRIPT);
        top_scripts.push('\n');
    }
    top_scripts.push_str(GOOGLE_PROMO_BLOCK_SCRIPT);
    top_scripts.push('\n');
    if extras.youtube_adblock {
        top_scripts.push_str(YOUTUBE_ADBLOCK_SCRIPT);
        top_scripts.push('\n');
    }
    if extras.video_pip {
        top_scripts.push_str(VIDEO_PIP_SCRIPT);
        top_scripts.push('\n');
    }
    if extras.cinema_dimmer {
        top_scripts.push_str(CINEMA_DIMMER_SCRIPT);
        top_scripts.push('\n');
    }
    if extras.audio_boost {
        top_scripts.push_str(AUDIO_BOOST_SCRIPT);
        top_scripts.push('\n');
    }
    if extras.json_formatter {
        top_scripts.push_str(JSON_FORMATTER_SCRIPT);
        top_scripts.push('\n');
    }
    format!("{}\nif (window === window.top) {{\n{}}}", core, top_scripts)
}

/// Floating Picture-in-Picture pop-out button over HTML5 videos (event-driven, zero polling).
pub const VIDEO_PIP_SCRIPT: &str = r#"
(function() {
  if (window.__moonPipInit) return;
  // Non-enumerable: pages cannot list these helpers
  Object.defineProperty(window, '__moonPipInit', { value: true, writable: true, enumerable: false, configurable: true });
  Object.defineProperty(window, '__moonTriggerPip', { value: null, writable: true, enumerable: false, configurable: true });
  if (!document.pictureInPictureEnabled) return;

  var pipBtn = null;
  var currentVideo = null;
  var hideTimer = null;

  function ensureBtn() {
    if (pipBtn) return pipBtn;
    pipBtn = document.createElement('button');
    pipBtn.id = 'moon-pip-btn';
    pipBtn.textContent = '⧉ Pop-out';
    pipBtn.title = 'Pop out video (Picture-in-Picture)';
    pipBtn.style.cssText = [
      'position:fixed',
      'z-index:2147483647',
      'display:none',
      'padding:4px 9px',
      'border-radius:6px',
      'border:1px solid rgba(124,140,255,0.55)',
      'background:rgba(13,15,23,0.88)',
      'color:#e6ebff',
      'font:600 11px/1.2 Segoe UI,system-ui,sans-serif',
      'cursor:pointer',
      'box-shadow:0 4px 12px rgba(0,0,0,0.45)'
    ].join(';');
    pipBtn.addEventListener('mouseenter', function() {
      if (hideTimer) { clearTimeout(hideTimer); hideTimer = null; }
    });
    pipBtn.addEventListener('mouseleave', function() {
      scheduleHide();
    });
    pipBtn.addEventListener('click', function(e) {
      e.preventDefault();
      e.stopPropagation();
      if (!currentVideo) return;
      try {
        if (document.pictureInPictureElement === currentVideo) {
          document.exitPictureInPicture();
        } else {
          currentVideo.removeAttribute('disablepictureinpicture');
          currentVideo.requestPictureInPicture();
        }
      } catch (_) {}
    });
    (document.body || document.documentElement).appendChild(pipBtn);
    return pipBtn;
  }

  function scheduleHide() {
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(function() {
      if (pipBtn) pipBtn.style.display = 'none';
    }, 900);
  }

  function showForVideo(v) {
    if (!v || v.tagName !== 'VIDEO') return;
    var r = v.getBoundingClientRect();
    if (r.width < 180 || r.height < 100) return;
    currentVideo = v;
    var btn = ensureBtn();
    btn.style.top = Math.max(8, r.top + 10) + 'px';
    btn.style.left = Math.max(8, Math.min(window.innerWidth - 96, r.right - 88)) + 'px';
    btn.style.display = 'block';
    if (hideTimer) clearTimeout(hideTimer);
  }

  document.addEventListener('mouseover', function(e) {
    var t = e.target;
    if (!t) return;
    if (t.tagName === 'VIDEO') { showForVideo(t); return; }
    if (document.getElementsByTagName('video').length === 0) return;
    if (t.closest) {
      var wrap = t.closest('.html5-video-player, [class*="player"], [class*="video"]');
      if (wrap) {
        var v = wrap.querySelector('video');
        if (v) showForVideo(v);
      }
    }
  }, true);

  document.addEventListener('mouseout', function(e) {
    if (e.target && e.target.tagName === 'VIDEO') scheduleHide();
  }, true);

  window.__moonTriggerPip = function() {
    var vids = Array.prototype.slice.call(document.querySelectorAll('video'))
      .filter(function(v) { var r = v.getBoundingClientRect(); return r.width > 100 && r.height > 80; });
    vids.sort(function(a, b) {
      return (b.paused ? 0 : 1000000) + (b.clientWidth * b.clientHeight) - ((a.paused ? 0 : 1000000) + (a.clientWidth * a.clientHeight));
    });
    var v = vids[0];
    if (!v) return false;
    try {
      v.removeAttribute('disablepictureinpicture');
      if (document.pictureInPictureElement) document.exitPictureInPicture();
      else v.requestPictureInPicture();
      return true;
    } catch (_) { return false; }
  };
})();
"#;

/// Per-site Force Dark Mode CSS injector.
pub fn build_force_dark_js(enable: bool) -> String {
    if !enable {
        return r#"(function(){ var s = document.getElementById('moon-force-dark-css'); if (s) s.remove(); })();"#.to_string();
    }
    r#"(function(){
      if (document.getElementById('moon-force-dark-css')) return;
      var s = document.createElement('style');
      s.id = 'moon-force-dark-css';
      s.textContent = [
        'html { filter: invert(0.92) hue-rotate(180deg) !important; background: #11131a !important; color-scheme: dark !important; }',
        'img, video, picture, canvas, svg, iframe, embed, object, [style*="background-image"] { filter: invert(1) hue-rotate(180deg) !important; }',
        'img svg, picture img { filter: none !important; }'
      ].join('\n');
      (document.head || document.documentElement).appendChild(s);
    })();"#.to_string()
}

/// Lightweight on-demand Reader Mode toggle (zero external libs, zero idle RAM when inactive).
pub fn build_reader_mode_js(accent: &str, font_size: u32, width: &str, font: &str, theme: &str, spacing: &str) -> String {
    let accent_q = serde_json::to_string(if accent.starts_with('#') { accent } else { "#7c8cff" })
        .unwrap_or_else(|_| "\"#7c8cff\"".to_string());
    let size = font_size.clamp(13, 28);
    let width_key = match width {
        "narrow" | "wide" => width,
        _ => "medium",
    };
    let font_key = match font {
        "sans" | "mono" => font,
        _ => "serif",
    };
    let width_q = serde_json::to_string(width_key).unwrap();
    let font_q = serde_json::to_string(font_key).unwrap();
    let theme_key = match theme {
        "sepia" | "paper" => theme,
        _ => "night",
    };
    let spacing_key = match spacing {
        "compact" | "relaxed" => spacing,
        _ => "normal",
    };
    let theme_q = serde_json::to_string(theme_key).unwrap();
    let spacing_q = serde_json::to_string(spacing_key).unwrap();
    format!(
        r#"(function() {{
  var existing = document.getElementById('moon-reader-overlay');
  if (existing) {{
    if (window.__moonReaderKeyHandler) {{
      document.removeEventListener('keydown', window.__moonReaderKeyHandler, true);
      window.__moonReaderKeyHandler = null;
    }}
    existing.remove();
    document.documentElement.style.overflow = '';
    return;
  }}

  var accent = {accent_q};
  var curSize = {size};
  var curWidth = {width_q};
  var curFont = {font_q};
  var curTheme = {theme_q};
  var curSpacing = {spacing_q};
  var themes = {{
    night: {{ bg: '#0d0f17', fg: '#e6ebff', muted: '#8c96b8', bar: 'rgba(18,22,36,0.96)', btn: '#1b2238', line: '#2e3859', heading: '#ffffff' }},
    sepia: {{ bg: '#f3ead7', fg: '#3d3124', muted: '#6d5a45', bar: 'rgba(244,236,216,0.96)', btn: '#e7dcc4', line: '#d2c3a4', heading: '#2a2118' }},
    paper: {{ bg: '#f7f6f2', fg: '#1d2130', muted: '#5c6478', bar: 'rgba(255,255,255,0.96)', btn: '#eceef3', line: '#d5d9e2', heading: '#12151f' }}
  }};
  var spacings = {{ compact: '1.45', normal: '1.78', relaxed: '2.05' }};
  var widths = {{ narrow: '580px', medium: '740px', wide: '940px' }};
  var fonts = {{
    sans: '"Segoe UI", system-ui, -apple-system, sans-serif',
    serif: 'Georgia, "Times New Roman", serif',
    mono: '"Cascadia Code", Consolas, ui-monospace, monospace'
  }};

  function postMsg(obj) {{
    try {{
      var s = JSON.stringify(obj);
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {{
        window.chrome.webview.postMessage(s);
      }} else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) {{
        window.webkit.messageHandlers.moon.postMessage(s);
      }}
    }} catch (_) {{}}
  }}

  function savePrefs() {{
    postMsg({{ type: 'moon_reader_prefs', font_size: curSize, width: curWidth, font: curFont, theme: curTheme, spacing: curSpacing }});
  }}

  function pickRoot() {{
    var direct = document.querySelector('article') || document.querySelector('main') || document.querySelector('[role="main"]');
    if (direct && (direct.innerText || '').trim().length > 260) return direct;
    var best = null, bestScore = 0;
    var cands = document.querySelectorAll('article, main, section, div');
    for (var i = 0; i < cands.length; i++) {{
      var el = cands[i];
      if (el.closest('nav, header, footer, aside, [role="navigation"], [role="banner"], [role="complementary"]')) continue;
      var cls = ((el.className || '') + ' ' + (el.id || '')).toLowerCase();
      if (/(sidebar|menu|nav|footer|header|comment|cookie|popup|modal|banner|advert)/.test(cls)) continue;
      var ps = el.querySelectorAll('p');
      if (ps.length < 2) continue;
      var len = 0;
      for (var j = 0; j < ps.length; j++) {{
        var t = (ps[j].innerText || '').trim();
        if (t.length > 30) len += t.length;
      }}
      if (len > bestScore) {{ bestScore = len; best = el; }}
    }}
    return best || direct || document.body;
  }}

  var root = pickRoot();
  if (!root) return;
  var h1El = root.querySelector('h1') || document.querySelector('h1');
  var title = (h1El && h1El.innerText && h1El.innerText.trim()) || document.title || location.hostname;
  var nodes = Array.prototype.slice.call(root.querySelectorAll('h1,h2,h3,h4,p,blockquote,pre,ul,ol,figure,img'))
    .filter(function(el) {{
      if (el.closest('nav, header, footer, aside, form, script, style, [role="navigation"], [role="banner"], [role="complementary"], [aria-hidden="true"]')) return false;
      var cls = ((el.className || '') + ' ' + (el.id || '')).toLowerCase();
      if (/(advert|sponsored|cookie|popup|newsletter|share-bar|social-share|sidebar)/.test(cls)) return false;
      if (el.tagName === 'IMG') {{
        if (el.closest('figure')) return false;
        var w = el.naturalWidth || el.width || 0;
        var h = el.naturalHeight || el.height || 0;
        return w >= 180 && h >= 100 && /^https?:|^data:image\//.test(el.src || '');
      }}
      if (el.tagName === 'FIGURE') return Boolean(el.querySelector('img'));
      if (el.tagName === 'P' && el.closest('blockquote, li')) return false;
      var txt = (el.innerText || '').trim();
      return txt.length > 20 || /^H[1-4]$/.test(el.tagName) || el.tagName === 'PRE';
    }});

  var overlay = document.createElement('div');
  overlay.id = 'moon-reader-overlay';
  overlay.style.cssText = 'position:fixed;inset:0;z-index:2147483647;overflow-y:auto;padding:118px 24px 96px;box-sizing:border-box;';
  overlay.style.fontFamily = fonts[curFont] || fonts.serif;
  overlay.style.lineHeight = spacings[curSpacing] || spacings.normal;

  var bar = document.createElement('div');
  bar.id = 'moon-reader-bar';
  bar.style.cssText = 'position:fixed;top:14px;left:50%;transform:translateX(-50%);display:flex;align-items:center;gap:6px;flex-wrap:wrap;background:rgba(18,22,36,0.96);border:1px solid ' + accent + ';border-radius:12px;padding:6px 10px;font-family:"Segoe UI",system-ui,sans-serif;font-size:12px;box-shadow:0 10px 30px rgba(0,0,0,0.55);z-index:2147483647;backdrop-filter:blur(10px);';

  var container = document.createElement('article');
  container.style.cssText = 'margin:0 auto;transition:max-width .15s ease;';
  container.style.maxWidth = widths[curWidth] || widths.medium;
  container.style.fontSize = curSize + 'px';

  var btnStyleBase = 'background:#1b2238;color:#e6ebff;border:1px solid #2e3859;border-radius:7px;padding:4px 9px;cursor:pointer;font-size:12px;line-height:1.3;font-family:inherit;';
  var sepStyle = 'width:1px;height:18px;background:#2b3454;margin:0 2px;';

  function mkSep() {{ var s = document.createElement('span'); s.style.cssText = sepStyle; return s; }}
  function mkBtn(label, fn) {{
    var b = document.createElement('button');
    b.type = 'button';
    b.textContent = label;
    b.style.cssText = btnStyleBase;
    b.onclick = fn;
    return b;
  }}
  function styleActive(map, activeKey) {{
    Object.keys(map).forEach(function(k) {{
      var b = map[k];
      if (k === activeKey) {{
        b.style.background = accent;
        b.style.color = '#0b0e17';
        b.style.borderColor = accent;
        b.style.fontWeight = '600';
      }} else {{
        b.style.background = '#1b2238';
        b.style.color = '#e6ebff';
        b.style.borderColor = '#2e3859';
        b.style.fontWeight = '400';
      }}
    }});
  }}

  var sizeBadge = document.createElement('span');
  sizeBadge.textContent = curSize + 'px';
  sizeBadge.style.cssText = 'color:#9aa7cc;font-size:11px;min-width:30px;text-align:center;';

  bar.appendChild(mkBtn('A-', function() {{ curSize = Math.max(13, curSize - 1); container.style.fontSize = curSize + 'px'; sizeBadge.textContent = curSize + 'px'; savePrefs(); }}));
  bar.appendChild(sizeBadge);
  bar.appendChild(mkBtn('A+', function() {{ curSize = Math.min(28, curSize + 1); container.style.fontSize = curSize + 'px'; sizeBadge.textContent = curSize + 'px'; savePrefs(); }}));
  bar.appendChild(mkSep());

  var widthBtns = {{}};
  [['narrow','Narrow'],['medium','Medium'],['wide','Wide']].forEach(function(pair) {{
    var b = mkBtn(pair[1], function() {{
      curWidth = pair[0];
      container.style.maxWidth = widths[curWidth];
      styleActive(widthBtns, curWidth);
      savePrefs();
    }});
    widthBtns[pair[0]] = b;
    bar.appendChild(b);
  }});
  styleActive(widthBtns, curWidth);
  bar.appendChild(mkSep());

  var fontBtns = {{}};
  [['sans','Sans'],['serif','Serif'],['mono','Mono']].forEach(function(pair) {{
    var b = mkBtn(pair[1], function() {{
      curFont = pair[0];
      overlay.style.fontFamily = fonts[curFont];
      styleActive(fontBtns, curFont);
      savePrefs();
    }});
    fontBtns[pair[0]] = b;
    bar.appendChild(b);
  }});
  styleActive(fontBtns, curFont);
  bar.appendChild(mkSep());

  var themeBtns = {{}};
  [['night','Night'],['sepia','Sepia'],['paper','Paper']].forEach(function(pair) {{
    var b = mkBtn(pair[1], function() {{
      curTheme = pair[0];
      applyTheme();
      styleActive(themeBtns, curTheme);
      savePrefs();
    }});
    themeBtns[pair[0]] = b;
    bar.appendChild(b);
  }});
  bar.appendChild(mkSep());

  var spaceBtns = {{}};
  [['compact','Tight'],['normal','Normal'],['relaxed','Loose']].forEach(function(pair) {{
    var b = mkBtn(pair[1], function() {{
      curSpacing = pair[0];
      overlay.style.lineHeight = spacings[curSpacing] || spacings.normal;
      styleActive(spaceBtns, curSpacing);
      savePrefs();
    }});
    spaceBtns[pair[0]] = b;
    bar.appendChild(b);
  }});
  styleActive(spaceBtns, curSpacing);
  bar.appendChild(mkSep());

  function applyTheme() {{
    var t = themes[curTheme] || themes.night;
    overlay.style.background = t.bg;
    overlay.style.color = t.fg;
    bar.style.background = t.bar;
    bar.style.borderColor = accent;
    h1.style.color = t.heading;
    meta.style.color = t.muted;
    meta.style.borderBottomColor = t.line;
    sizeBadge.style.color = t.fg;
    var heads = container.querySelectorAll('h1,h2,h3,h4');
    for (var hi = 0; hi < heads.length; hi++) heads[hi].style.color = t.heading;
  }}

  function closeReader() {{
    if (window.__moonReaderKeyHandler) {{
      document.removeEventListener('keydown', window.__moonReaderKeyHandler, true);
      window.__moonReaderKeyHandler = null;
    }}
    overlay.remove();
    document.documentElement.style.overflow = '';
  }}
  var exitBtn = mkBtn('✕ Exit Reader', closeReader);
  exitBtn.style.borderColor = accent;
  bar.appendChild(exitBtn);

  window.__moonReaderKeyHandler = function(e) {{
    if (e.key === 'Escape') {{ e.preventDefault(); e.stopPropagation(); closeReader(); }}
    if (e.key === '+' || e.key === '=' ) {{
      e.preventDefault();
      curSize = Math.min(28, curSize + 1);
      container.style.fontSize = curSize + 'px';
      sizeBadge.textContent = curSize + 'px';
      savePrefs();
    }}
    if (e.key === '-' || e.key === '_') {{
      e.preventDefault();
      curSize = Math.max(13, curSize - 1);
      container.style.fontSize = curSize + 'px';
      sizeBadge.textContent = curSize + 'px';
      savePrefs();
    }}
  }};
  document.addEventListener('keydown', window.__moonReaderKeyHandler, true);

  var h1 = document.createElement('h1');
  h1.textContent = title;
  h1.style.cssText = 'font-size:1.75em;line-height:1.25;margin:0 0 10px;color:#ffffff;';
  container.appendChild(h1);

  var meta = document.createElement('div');
  var words = ((root.innerText || '').trim().match(/\S+/g) || []).length;
  var minutes = Math.max(1, Math.round(words / 220));
  meta.textContent = location.hostname + ' · ' + minutes + ' min read · MoonBrowser Reader Mode';
  meta.style.cssText = 'font-family:"Segoe UI",system-ui,sans-serif;font-size:12px;color:#8c96b8;margin-bottom:28px;padding-bottom:14px;border-bottom:1px solid #232a42;';
  container.appendChild(meta);

  if (nodes.length === 0) {{
    var p = document.createElement('p');
    p.textContent = (document.body.innerText || '').slice(0, 16000);
    p.style.whiteSpace = 'pre-wrap';
    container.appendChild(p);
  }} else {{
    var seen = new Set();
    nodes.forEach(function(el) {{
      if (el.tagName === 'IMG') {{
        var imOnly = document.createElement('img');
        imOnly.src = el.src;
        imOnly.alt = el.alt || '';
        imOnly.style.cssText = 'max-width:100%;height:auto;border-radius:10px;margin:18px 0;display:block;';
        container.appendChild(imOnly);
        return;
      }}
      if (el.tagName === 'FIGURE') {{
        var img = el.querySelector('img');
        if (!img || !img.src || !/^https?:|^data:image\//.test(img.src)) return;
        var fig = document.createElement('figure');
        fig.style.cssText = 'margin:20px 0;';
        var im = document.createElement('img');
        im.src = img.src;
        im.alt = img.alt || '';
        im.style.cssText = 'max-width:100%;height:auto;border-radius:10px;display:block;';
        fig.appendChild(im);
        var cap = el.querySelector('figcaption');
        if (cap && (cap.innerText || '').trim()) {{
          var fc = document.createElement('figcaption');
          fc.textContent = cap.innerText.trim();
          fc.style.cssText = 'font-size:0.8em;color:#8c96b8;margin-top:6px;';
          fig.appendChild(fc);
        }}
        container.appendChild(fig);
        return;
      }}
      var txt = (el.innerText || '').trim();
      if (!txt || seen.has(txt)) return;
      if (el.tagName === 'H1' && txt === title) return;
      seen.add(txt);
      var tag = el.tagName;
      if (tag === 'UL' || tag === 'OL') {{
        var list = document.createElement(tag);
        list.style.cssText = 'margin:0 0 18px;padding-left:24px;';
        var lis = el.querySelectorAll(':scope > li');
        for (var k = 0; k < lis.length; k++) {{
          var lt = (lis[k].innerText || '').trim();
          if (!lt) continue;
          var li = document.createElement('li');
          li.textContent = lt;
          li.style.cssText = 'margin:0 0 6px;';
          list.appendChild(li);
        }}
        if (list.children.length) container.appendChild(list);
        return;
      }}
      var clone = document.createElement(tag);
      clone.textContent = txt;
      if (/^H[1-4]$/.test(tag)) clone.style.cssText = 'margin:26px 0 10px;color:#ffffff;line-height:1.3;';
      else if (tag === 'BLOCKQUOTE') clone.style.cssText = 'border-left:3px solid ' + accent + ';padding-left:16px;color:#b9c4e6;margin:18px 0;font-style:italic;';
      else if (tag === 'PRE') clone.style.cssText = 'background:#141827;border:1px solid #242d47;padding:14px;border-radius:8px;overflow-x:auto;font-family:"Cascadia Code",Consolas,monospace;font-size:0.82em;line-height:1.5;margin:18px 0;';
      else clone.style.cssText = 'margin:0 0 18px;';
      container.appendChild(clone);
    }});
  }}

  var progress = document.createElement('div');
  progress.id = 'moon-reader-progress';
  progress.style.cssText = 'position:fixed;top:0;left:0;height:3px;width:0;background:' + accent + ';z-index:2147483647;';
  overlay.addEventListener('scroll', function() {{
    var max = overlay.scrollHeight - overlay.clientHeight;
    var pct = max > 0 ? Math.min(100, Math.round((overlay.scrollTop / max) * 100)) : 0;
    progress.style.width = pct + '%';
  }});

  overlay.appendChild(progress);
  overlay.appendChild(bar);
  overlay.appendChild(container);
  applyTheme();
  document.documentElement.style.overflow = 'hidden';
  document.body.appendChild(overlay);
  overlay.style.paddingTop = Math.max(118, Math.round(bar.getBoundingClientRect().height + 28)) + 'px';
}})();"#,
        accent_q = accent_q,
        size = size,
        width_q = width_q,
        font_q = font_q,
        theme_q = theme_q,
        spacing_q = spacing_q
    )
}

/// Interactive on-demand Element Picker ("Block this element" / Zap Mode).
/// Zero overhead when inactive; Esc cancels cleanly.
pub fn build_element_picker_js(accent: &str) -> String {
    let accent_q = serde_json::to_string(if accent.starts_with('#') { accent } else { "#7c8cff" })
        .unwrap_or_else(|_| "\"#7c8cff\"".to_string());
    format!(
        r#"(function() {{
  if (window.__moonZapCleanup) {{ window.__moonZapCleanup(); return; }}
  var accent = {accent_q};
  var box = document.createElement('div');
  box.id = 'moon-zap-box';
  box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483646;border:2px solid ' + accent + ';background:rgba(124,140,255,0.16);border-radius:4px;box-sizing:border-box;display:none;';
  var badge = document.createElement('div');
  badge.id = 'moon-zap-badge';
  badge.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;background:#111525;color:#eef2ff;border:1px solid ' + accent + ';border-radius:6px;padding:3px 8px;font:600 11px/1.3 "Segoe UI",system-ui,monospace;box-shadow:0 6px 18px rgba(0,0,0,0.5);max-width:360px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;display:none;';
  (document.body || document.documentElement).appendChild(box);
  (document.body || document.documentElement).appendChild(badge);

  function cssEsc(s) {{
    if (window.CSS && CSS.escape) return CSS.escape(s);
    return String(s).replace(/[^a-zA-Z0-9_-]/g, '\\$&');
  }}

  function buildSelector(el) {{
    if (!el || el.nodeType !== 1) return '';
    if (el.id && /^[a-zA-Z_][a-zA-Z0-9_-]{{0,64}}$/.test(el.id)) {{
      return '#' + cssEsc(el.id);
    }}
    var parts = [];
    var cur = el;
    for (var depth = 0; cur && cur.nodeType === 1 && depth < 4; depth++) {{
      if (cur === document.body || cur === document.documentElement) break;
      if (cur.id && /^[a-zA-Z_][a-zA-Z0-9_-]{{0,64}}$/.test(cur.id)) {{
        parts.unshift('#' + cssEsc(cur.id));
        break;
      }}
      var seg = cur.tagName.toLowerCase();
      if (cur.classList && cur.classList.length) {{
        var cls = [];
        for (var i = 0; i < cur.classList.length && cls.length < 2; i++) {{
          var c = cur.classList[i];
          if (c && c.length <= 40 && !/^(hover|active|focus|open|selected)$/.test(c)) cls.push('.' + cssEsc(c));
        }}
        if (cls.length) seg += cls.join('');
      }}
      parts.unshift(seg);
      var testSel = parts.join(' > ');
      try {{ if (document.querySelectorAll(testSel).length === 1) return testSel; }} catch (_) {{}}
      cur = cur.parentElement;
    }}
    return parts.join(' > ');
  }}

  function postMsg(obj) {{
    try {{
      var s = JSON.stringify(obj);
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {{
        window.chrome.webview.postMessage(s);
      }} else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) {{
        window.webkit.messageHandlers.moon.postMessage(s);
      }}
    }} catch (_) {{}}
  }}

  var lastEl = null;
  function onMove(e) {{
    var t = document.elementFromPoint(e.clientX, e.clientY);
    if (!t || t === box || t === badge || t === document.documentElement || t === document.body) {{
      box.style.display = 'none'; badge.style.display = 'none'; lastEl = null; return;
    }}
    lastEl = t;
    var r = t.getBoundingClientRect();
    box.style.display = 'block';
    box.style.left = r.left + 'px';
    box.style.top = r.top + 'px';
    box.style.width = Math.max(2, r.width) + 'px';
    box.style.height = Math.max(2, r.height) + 'px';
    var sel = buildSelector(t);
    badge.textContent = (sel || t.tagName.toLowerCase()) + '  (Click to block · Esc to cancel)';
    badge.style.display = 'block';
    badge.style.left = Math.min(window.innerWidth - 260, Math.max(8, r.left)) + 'px';
    badge.style.top = (r.top > 28 ? r.top - 26 : Math.min(window.innerHeight - 28, r.bottom + 6)) + 'px';
  }}

  function cleanup() {{
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
    box.remove();
    badge.remove();
    document.documentElement.style.cursor = '';
    window.__moonZapCleanup = null;
  }}

  function onClick(e) {{
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
    var target = lastEl || document.elementFromPoint(e.clientX, e.clientY);
    var sel = buildSelector(target);
    cleanup();
    if (sel) {{
      var st = document.getElementById('moon-custom-cosmetic-style');
      if (!st) {{
        st = document.createElement('style');
        st.id = 'moon-custom-cosmetic-style';
        (document.head || document.documentElement).appendChild(st);
      }}
      st.textContent += '\n' + sel + ' {{ display: none !important; }}';
      postMsg({{ type: 'moon_element_zapped', selector: sel }});
    }}
  }}

  function onKey(e) {{
    if (e.key === 'Escape') {{
      e.preventDefault();
      e.stopPropagation();
      cleanup();
    }}
  }}

  document.documentElement.style.cursor = 'crosshair';
  document.addEventListener('mousemove', onMove, true);
  document.addEventListener('click', onClick, true);
  document.addEventListener('keydown', onKey, true);
  window.__moonZapCleanup = cleanup;
}})();"#,
        accent_q = accent_q
    )
}

/// Inject user's per-host custom cosmetic selectors (only called when host has saved rules).
/// Sanitizes a user/element-picker CSS selector so it cannot break out of a
/// `selector { display: none !important; }` rule or inject arbitrary CSS/URLs.
pub fn sanitize_cosmetic_selector(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.chars().any(|c| matches!(c, '{' | '}' | ';' | '@' | '\n' | '\r' | '\0' | '<'))
        || trimmed.contains("/*")
        || trimmed.contains("*/")
        || lower.contains("url(")
        || lower.contains("expression(")
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn build_custom_cosmetic_inject_js(selectors: &[String]) -> String {
    let safe: Vec<String> = selectors
        .iter()
        .filter_map(|s| sanitize_cosmetic_selector(s))
        .take(100)
        .collect();
    if safe.is_empty() {
        return String::new();
    }
    let css = format!("{} {{ display: none !important; }}\n", safe.join(", "));
    let escaped = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(){{
          var css = {escaped};
          var el = document.getElementById('moon-custom-cosmetic-style');
          if (!el) {{
            el = document.createElement('style');
            el.id = 'moon-custom-cosmetic-style';
            (document.head || document.documentElement).appendChild(el);
          }}
          el.textContent = css;
        }})();"#,
        escaped = escaped
    )
}

pub const CLEAR_CUSTOM_COSMETIC_JS: &str = r#"(function(){ var el = document.getElementById('moon-custom-cosmetic-style'); if (el) el.remove(); })();"#;

/// On-demand Picture-in-Picture toggle for active or largest visible <video>.
pub const TRIGGER_PIP_JS: &str = r#"(function(){
  function postMsg(obj) {
    try {
      var s = JSON.stringify(obj);
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) window.chrome.webview.postMessage(s);
      else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) window.webkit.messageHandlers.moon.postMessage(s);
    } catch (_) {}
  }
  try {
    if (document.pictureInPictureElement) {
      document.exitPictureInPicture().catch(function(){});
      postMsg({ type: 'moon_pip_result', found: true, active: false });
      return;
    }
    var vids = Array.prototype.slice.call(document.querySelectorAll('video'));
    var best = null, bestScore = -1;
    for (var i = 0; i < vids.length; i++) {
      var v = vids[i];
      var r = v.getBoundingClientRect();
      var area = Math.max(0, r.width) * Math.max(0, r.height);
      if (area < 100 && v.readyState === 0) continue;
      var score = area + (!v.paused && !v.ended ? 10000000 : 0);
      if (score > bestScore) { bestScore = score; best = v; }
    }
    if (best && typeof best.requestPictureInPicture === 'function') {
      best.disablePictureInPicture = false;
      best.requestPictureInPicture().then(function(){
        postMsg({ type: 'moon_pip_result', found: true, active: true });
      }).catch(function(){
        postMsg({ type: 'moon_pip_result', found: false, active: false });
      });
    } else {
      postMsg({ type: 'moon_pip_result', found: false, active: false });
    }
  } catch (_) {
    postMsg({ type: 'moon_pip_result', found: false, active: false });
  }
})();"#;

/// Optional Currency & Unit Selection/Hover Converter (OFF by default!).
pub const HOVER_CONVERTER_SCRIPT: &str = r#"
(function() {
  if (window.__moonConvInit) return;
  window.__moonConvInit = true;

  // Approximate reference rates vs USD (offline, zero background requests)
  var RATES = { USD: 1, EUR: 0.92, GBP: 0.79, JPY: 152, TRY: 35.5, CAD: 1.40, AUD: 1.54 };
  var tip = null;

  function showTip(text, x, y) {
    if (!tip) {
      tip = document.createElement('div');
      tip.id = 'moon-conv-tip';
      tip.style.cssText = 'position:fixed;z-index:2147483647;background:#151a2c;color:#e6ebff;border:1px solid #7c8cff;border-radius:8px;padding:6px 10px;font:500 12px/1.35 Segoe UI,sans-serif;box-shadow:0 6px 18px rgba(0,0,0,0.5);pointer-events:none;max-width:280px;';
      (document.body || document.documentElement).appendChild(tip);
    }
    tip.textContent = text;
    tip.style.left = Math.min(window.innerWidth - 240, Math.max(8, x + 12)) + 'px';
    tip.style.top = Math.min(window.innerHeight - 60, Math.max(8, y - 36)) + 'px';
    tip.style.display = 'block';
  }

  function hideTip() {
    if (tip) tip.style.display = 'none';
  }

  function tryConvert(raw) {
    var s = (raw || '').trim();
    if (!s || s.length > 40) return null;
    // Currency
    var cm = s.match(/^(\$|€|£|¥|₺|USD|EUR|GBP|JPY|TRY)\s*([\d,]+(?:\.\d+)?)$/i)
          || s.match(/^([\d,]+(?:\.\d+)?)\s*(USD|EUR|GBP|JPY|TRY|\$|€|£|¥|₺)$/i);
    if (cm) {
      var isFirstSym = /^(\$|€|£|¥|₺|USD|EUR|GBP|JPY|TRY)$/i.test(cm[1]);
      var sym = (isFirstSym ? cm[1] : cm[2]).toUpperCase();
      var num = parseFloat((isFirstSym ? cm[2] : cm[1]).replace(/,/g, ''));
      if (!isFinite(num)) return null;
      var map = { '$': 'USD', '€': 'EUR', '£': 'GBP', '¥': 'JPY', '₺': 'TRY' };
      var code = map[sym] || sym;
      if (!RATES[code]) return null;
      var usd = num / RATES[code];
      var out = [];
      ['USD', 'EUR', 'GBP', 'JPY', 'TRY'].forEach(function(t) {
        if (t !== code) {
          var v = usd * RATES[t];
          out.push((t === 'JPY' ? Math.round(v).toLocaleString() : v.toFixed(2)) + ' ' + t);
        }
      });
      return out.slice(0, 3).join(' · ');
    }
    // Units
    var um = s.match(/^(-?[\d,]+(?:\.\d+)?)\s*(°?f|°?c|km|mi|miles?|mph|km\/h|kph|lbs?|pounds?|kg|oz|g|ft|feet|in|inch(?:es)?|cm|m|gal|l|liters?|ml)$/i);
    if (um) {
      var val = parseFloat(um[1].replace(/,/g, ''));
      var u = um[2].toLowerCase().replace('°', '');
      if (!isFinite(val)) return null;
      if (u === 'f') return ((val - 32) * 5 / 9).toFixed(1) + ' °C';
      if (u === 'c') return (val * 9 / 5 + 32).toFixed(1) + ' °F';
      if (u === 'km') return (val * 0.621371).toFixed(2) + ' mi';
      if (u === 'mi' || u === 'mile' || u === 'miles') return (val * 1.60934).toFixed(2) + ' km';
      if (u === 'mph') return (val * 1.60934).toFixed(1) + ' km/h';
      if (u === 'km/h' || u === 'kph') return (val * 0.621371).toFixed(1) + ' mph';
      if (u === 'lb' || u === 'lbs' || u === 'pound' || u === 'pounds') return (val * 0.453592).toFixed(2) + ' kg';
      if (u === 'kg') return (val * 2.20462).toFixed(2) + ' lbs';
      if (u === 'oz') return (val * 28.3495).toFixed(1) + ' g';
      if (u === 'g') return (val * 0.035274).toFixed(2) + ' oz';
      if (u === 'ft' || u === 'feet') return (val * 30.48).toFixed(1) + ' cm (' + (val * 0.3048).toFixed(2) + ' m)';
      if (u === 'in' || u === 'inch' || u === 'inches') return (val * 2.54).toFixed(2) + ' cm';
      if (u === 'cm') return (val / 2.54).toFixed(2) + ' in';
      if (u === 'm') return (val * 3.28084).toFixed(2) + ' ft';
      if (u === 'gal') return (val * 3.78541).toFixed(2) + ' L';
      if (u === 'l' || u === 'liter' || u === 'liters') return (val * 0.264172).toFixed(2) + ' gal';
      if (u === 'ml') return (val * 0.033814).toFixed(2) + ' fl oz';
    }
    return null;
  }

  document.addEventListener('mouseup', function(e) {
    var sel = (window.getSelection ? window.getSelection().toString() : '').trim();
    var conv = tryConvert(sel);
    if (conv) showTip(conv, e.clientX, e.clientY);
    else hideTip();
  });
  document.addEventListener('mousedown', hideTip);
})();
"#;

pub const PASSWORD_MANAGER_SCRIPT: &str = r#"
(function() {
  if (window.__moonPwdInit) return;
  // Non-enumerable: pages cannot list these helpers
  Object.defineProperty(window, '__moonPwdInit', { value: true, writable: true, enumerable: false, configurable: true });
  Object.defineProperty(window, '__moonAutofill', { value: null, writable: true, enumerable: false, configurable: true });

  function findUsernameInput(root, pwInput) {
    const scope = pwInput.form || root || document;
    const candidates = Array.from(scope.querySelectorAll(
      'input[type="email"], input[type="text"], input[type="tel"], input:not([type])'
    )).filter(el => {
      if (el.disabled || el.readOnly || el.type === 'hidden') return false;
      const rect = el.getBoundingClientRect();
      return rect.width > 0 && rect.height > 0;
    });
    if (candidates.length === 0) return null;
    const scored = candidates.map(el => {
      let score = 0;
      const ac = (el.autocomplete || '').toLowerCase();
      const nm = ((el.name || '') + ' ' + (el.id || '') + ' ' + (el.placeholder || '')).toLowerCase();
      if (ac.includes('username') || ac.includes('email')) score += 10;
      if (el.type === 'email') score += 6;
      if (/user|email|login|account|id/.test(nm)) score += 5;
      if (el.value && el.value.trim().length > 0) score += 2;
      return { el, score };
    });
    scored.sort((a, b) => b.score - a.score);
    return scored[0].el;
  }

  let lastSentKey = '';
  function reportCredentials(pwInput) {
    if (!pwInput || !pwInput.value) return;
    const userInput = findUsernameInput(document, pwInput);
    const username = userInput ? userInput.value.trim() : '';
    const password = pwInput.value;
    if (!password || password.length < 1) return;
    const origin = location.origin;
    if (!origin || origin === 'null') return;
    const key = origin + '|' + username + '|' + password.length;
    if (key === lastSentKey) return;
    lastSentKey = key;
    try {
      const msg = JSON.stringify({
        type: 'moon_login_submit',
        origin: origin,
        username: username,
        password: password
      });
      if (window.chrome && window.chrome.webview) {
        window.chrome.webview.postMessage(msg);
      } else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) {
        // WebKitGTK (Linux): offer to save the submitted login.
        window.webkit.messageHandlers.moon.postMessage(msg);
      }
    } catch (_) {}
  }

  document.addEventListener('submit', function(e) {
    const form = e.target;
    if (!form || !form.querySelector) return;
    const pw = form.querySelector('input[type="password"]');
    if (pw && pw.value) {
      reportCredentials(pw);
    }
  }, true);

  document.addEventListener('click', function(e) {
    const btn = e.target && e.target.closest ? e.target.closest('button, input[type="submit"], [role="button"]') : null;
    if (!btn) return;
    const scope = btn.form || document;
    const pw = scope.querySelector('input[type="password"]');
    if (pw && pw.value) {
      reportCredentials(pw);
    }
  }, true);

  document.addEventListener('keydown', function(e) {
    if (e.key !== 'Enter') return;
    const active = document.activeElement;
    if (active && active.tagName === 'INPUT' && active.type === 'password' && active.value) {
      reportCredentials(active);
    }
  }, true);

  let requestedOrigin = '';
  function notifyAutofillReady() {
    const pw = document.querySelector('input[type="password"]');
    if (!pw) return;
    const origin = location.origin;
    if (!origin || origin === 'null' || requestedOrigin === origin) return;
    requestedOrigin = origin;
    try {
      const msg = JSON.stringify({
        type: 'moon_autofill_ready',
        origin: origin
      });
      if (window.chrome && window.chrome.webview) {
        window.chrome.webview.postMessage(msg);
      } else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) {
        // WebKitGTK (Linux): same request, gated natively on a recent real user input.
        window.webkit.messageHandlers.moon.postMessage(msg);
      }
    } catch (_) {}
  }

  function setNativeValue(el, val) {
    const proto = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
    if (proto && proto.set) {
      proto.set.call(el, val);
    } else {
      el.value = val;
    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }

  window.__moonAutofill = function(username, password) {
    const pwInputs = Array.from(document.querySelectorAll('input[type="password"]')).filter(el => !el.disabled && !el.readOnly);
    if (pwInputs.length === 0) return false;
    const pw = pwInputs[0];
    const user = findUsernameInput(document, pw);
    if (user && username) {
      setNativeValue(user, username);
    }
    if (password) {
      setNativeValue(pw, password);
    }
    return true;
  };

  // Security: never request saved credentials on page load. Only a real (trusted) user
  // interaction with a login field asks the browser to autofill, and the native side also
  // requires a recent hardware mouse/keyboard input before releasing any password.
  function onLoginFieldGesture(e) {
    if (!e || e.isTrusted !== true) return;
    const t = e.target;
    if (!t || t.tagName !== 'INPUT') return;
    const ty = (t.type || 'text').toLowerCase();
    if (ty === 'password' || ty === 'email' || ty === 'text' || ty === 'tel' || ty === 'username') {
      requestedOrigin = '';
      notifyAutofillReady();
    }
  }
  document.addEventListener('focusin', onLoginFieldGesture, true);
  document.addEventListener('pointerdown', onLoginFieldGesture, true);
  document.addEventListener('keydown', onLoginFieldGesture, true);
})();
"#;

pub const YOUTUBE_ADBLOCK_SCRIPT: &str = r#"
(function() {
  if (!/(^|\.)youtube\.com$|(^|\.)youtu\.be$/.test(location.hostname)) return;
  if (window.__moonYtAdblock) return;
  window.__moonYtAdblock = true;

  function stripAds(obj) {
    if (!obj || typeof obj !== 'object') return obj;
    try {
      if ('adPlacements' in obj) obj.adPlacements = [];
      if ('playerAds' in obj) obj.playerAds = [];
      if ('adSlots' in obj) obj.adSlots = [];
      if ('adBreakHeartbeatParams' in obj) delete obj.adBreakHeartbeatParams;
      if ('mealbarPromoRenderer' in obj) delete obj.mealbarPromoRenderer;
      if ('upsellDialogRenderer' in obj) delete obj.upsellDialogRenderer;
      if (obj.auxiliaryUi && obj.auxiliaryUi.messageRenderers) {
        delete obj.auxiliaryUi.messageRenderers.upsellDialogRenderer;
        delete obj.auxiliaryUi.messageRenderers.mealbarPromoRenderer;
      }
      if (obj.playerResponse && typeof obj.playerResponse === 'object') {
        stripAds(obj.playerResponse);
      }
    } catch (_) {}
    return obj;
  }

  const origParse = JSON.parse;
  JSON.parse = function() {
    const res = origParse.apply(this, arguments);
    return stripAds(res);
  };

  if (window.Response && Response.prototype.json) {
    const origJson = Response.prototype.json;
    Response.prototype.json = function() {
      return origJson.apply(this, arguments).then(data => stripAds(data));
    };
  }

  let _ytpr = window.ytInitialPlayerResponse;
  if (_ytpr) stripAds(_ytpr);
  try {
    Object.defineProperty(window, 'ytInitialPlayerResponse', {
      configurable: true,
      get: function() { return _ytpr; },
      set: function(v) { _ytpr = stripAds(v); }
    });
  } catch (_) {}

  const ytCss = `
    ytd-ad-slot-renderer,
    ytd-in-feed-ad-layout-renderer,
    ytd-banner-promo-renderer,
    ytd-promoted-sparkles-web-renderer,
    ytd-promoted-video-renderer,
    ytd-display-ad-renderer,
    ytd-companion-slot-renderer,
    ytd-action-companion-ad-renderer,
    ytd-statement-banner-renderer,
    ytd-mealbar-promo-renderer,
    ytm-mealbar-promo-renderer,
    yt-mealbar-promo-renderer,
    ytd-popup-container > .ytd-popup-container > #contentWrapper > .ytd-popup-container[position-type="OPEN_POPUP_POSITION_BOTTOMLEFT"],
    #player-ads,
    #masthead-ad,
    .ytd-merch-shelf-renderer,
    .ytp-ad-overlay-container,
    .ytp-ad-text-overlay,
    .ytp-ad-image-overlay,
    .ytp-ad-module .ytp-ad-player-overlay-instream-info {
      display: none !important;
    }
  `;

  function injectYtCss() {
    if (document.getElementById('moon-yt-ad-css')) return;
    const root = document.head || document.documentElement;
    if (!root) return;
    const style = document.createElement('style');
    style.id = 'moon-yt-ad-css';
    style.textContent = ytCss;
    root.appendChild(style);
  }

  let adRetryTimer = null;
  let observedPlayer = null;
  let playerObserver = null;

  function checkAndSkipAd() {
    injectYtCss();
    const player = document.querySelector('.html5-video-player');
    if (!player) return;
    if (player !== observedPlayer) {
      observedPlayer = player;
      if (playerObserver) playerObserver.disconnect();
      playerObserver = new MutationObserver(checkAndSkipAd);
      playerObserver.observe(player, { attributes: true, attributeFilter: ['class'] });
    }
    const isAd = player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting');
    if (isAd) {
      const video = player.querySelector('video');
      if (video) {
        video.muted = true;
        if (isFinite(video.duration) && video.duration > 0) {
          video.currentTime = video.duration;
        }
        video.playbackRate = 16;
      }
      const skipBtns = document.querySelectorAll(
        '.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button-slot button'
      );
      skipBtns.forEach(b => { try { b.click(); } catch (_) {} });
      if (!adRetryTimer) {
        adRetryTimer = setTimeout(function() {
          adRetryTimer = null;
          checkAndSkipAd();
        }, 220);
      }
    }
  }

  function attachYtHooks() {
    checkAndSkipAd();
    const root = document.documentElement || document;
    const bootMo = new MutationObserver(function() {
      if (document.querySelector('.html5-video-player') !== observedPlayer) {
        checkAndSkipAd();
      }
    });
    bootMo.observe(root, { childList: true, subtree: true });
    window.addEventListener('yt-navigate-finish', checkAndSkipAd);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', attachYtHooks);
  } else {
    attachYtHooks();
  }
})();
"#;

pub const GOOGLE_PROMO_BLOCK_SCRIPT: &str = r#"
(function() {
  var host = (location.hostname || '').toLowerCase();
  if (!/(^|\.)google\.[a-z.]+$/.test(host)) return;
  if (/^accounts\.google\./.test(host)) return;
  if (window.__moonGooglePromoInit) return;
  window.__moonGooglePromoInit = true;

  var promoCss = [
    'iframe[name="callout"]',
    'iframe[src*="/widget/callout"]',
    'iframe[src*="ogs.google."][src*="callout"]',
    '[aria-describedby="promo_desc_id"]',
    '[jsaction*="promotion.dismiss"]',
    'div[data-promo-id]',
    '#promos',
    '#gb-promo',
    'mobile-promo',
    '#sdppromo',
    '#speedbump'
  ].join(', ') + ' { display: none !important; visibility: hidden !important; pointer-events: none !important; width: 0 !important; height: 0 !important; }';

  function injectCss() {
    if (document.getElementById('moon-google-promo-css')) return;
    var root = document.head || document.documentElement;
    if (!root) return;
    var s = document.createElement('style');
    s.id = 'moon-google-promo-css';
    s.textContent = promoCss;
    root.appendChild(s);
  }

  var PROMO_RE = /Google\s*のブラウザ|Chrome\s*をご利用ください|Chrome\s*をダウンロード|Chrome\s*を使用しない|Switch to Chrome|Google recommends using Chrome|Download Chrome|Try Chrome|Choose Chrome|Get Chrome|Make Google your homepage|Google\s*をホームページ|Stay signed out|ログアウト状態を維持|ログアウトのままにする/i;

  function hideNode(el) {
    if (!el || el.nodeType !== 1) return;
    if (el.tagName === 'BODY' || el.tagName === 'HTML' || el.tagName === 'MAIN') return;
    el.style.setProperty('display', 'none', 'important');
    el.setAttribute('aria-hidden', 'true');
  }

  function isProtectedSearchArea(el) {
    return Boolean(el.closest && el.closest('#search, #rso, #center_col, form[action="/search"]'));
  }

  function checkElement(el) {
    if (!el || el.nodeType !== 1) return;
    if (el.tagName === 'IFRAME') {
      var nm = (el.getAttribute('name') || '').toLowerCase();
      var src = (el.getAttribute('src') || '').toLowerCase();
      if (nm === 'callout' || src.indexOf('/widget/callout') >= 0) {
        hideNode(el);
        var p = el.parentElement;
        if (p && p.tagName === 'DIV' && p.childElementCount === 1 && !isProtectedSearchArea(p)) {
          hideNode(p);
        }
        return;
      }
    }
    var iframes = el.querySelectorAll ? el.querySelectorAll('iframe[name="callout"], iframe[src*="/widget/callout"]') : [];
    for (var i = 0; i < iframes.length; i++) {
      hideNode(iframes[i]);
      var par = iframes[i].parentElement;
      if (par && par.tagName === 'DIV' && par.childElementCount === 1 && !isProtectedSearchArea(par)) {
        hideNode(par);
      }
    }

    var candidates = [];
    if (el.matches && el.matches('[role="dialog"], [role="alertdialog"], [aria-modal="true"], [aria-describedby="promo_desc_id"], [jsaction*="promotion"], g-dialog, mobile-promo, #promos, #gb-promo')) {
      candidates.push(el);
    }
    if (el.querySelectorAll) {
      var found = el.querySelectorAll('[role="dialog"], [role="alertdialog"], [aria-modal="true"], [aria-describedby="promo_desc_id"], [jsaction*="promotion"], g-dialog, mobile-promo');
      for (var j = 0; j < found.length; j++) candidates.push(found[j]);
    }
    for (var k = 0; k < candidates.length; k++) {
      var c = candidates[k];
      if (!c || isProtectedSearchArea(c)) continue;
      if (c.hasAttribute('aria-describedby') && c.getAttribute('aria-describedby') === 'promo_desc_id') {
        hideNode(c);
        continue;
      }
      var txt = (c.textContent || '').trim();
      if (txt.length > 0 && txt.length < 700 && PROMO_RE.test(txt)) {
        hideNode(c);
      }
    }
  }

  injectCss();

  function startObserver() {
    injectCss();
    if (document.body) checkElement(document.body);
    var root = document.documentElement || document;
    var mo = new MutationObserver(function(mutations) {
      for (var i = 0; i < mutations.length; i++) {
        var added = mutations[i].addedNodes;
        for (var j = 0; j < added.length; j++) {
          if (added[j].nodeType === 1) checkElement(added[j]);
        }
      }
    });
    mo.observe(root, { childList: true, subtree: true });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', startObserver);
  } else {
    startObserver();
  }
})();
"#;

pub fn build_cosmetic_inject_js(selectors: &[String]) -> String {
    if selectors.is_empty() {
        return String::new();
    }
    let limited: Vec<&str> = selectors
        .iter()
        .take(1500)
        .map(|s| s.as_str().trim())
        .filter(|s| {
            !s.is_empty()
                && !s.contains("</style")
                && !s.contains(":style(")
                && !s.contains(":has-text(")
                && !s.contains(":-abp-")
                && !s.contains(":upward(")
                && !s.contains(":xpath(")
                && !s.contains(":matches-css(")
        })
        .collect();
    if limited.is_empty() {
        return String::new();
    }
    let mut css = String::new();
    for chunk in limited.chunks(80) {
        css.push_str(&chunk.join(", "));
        css.push_str(" { display: none !important; }\n");
    }
    let escaped = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(){{
          var css = {escaped};
          var el = document.getElementById('moon-cosmetic-style');
          if (el && el.textContent === css) return;
          if (!el) {{
            el = document.createElement('style');
            el.id = 'moon-cosmetic-style';
            (document.head || document.documentElement).appendChild(el);
          }}
          el.textContent = css;
        }})();"#,
        escaped = escaped
    )
}

pub fn build_autofill_js(username: &str, password: &str) -> String {
    let u = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".to_string());
    let p = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(u, p) {{
          if (window.__moonAutofill) {{
            window.__moonAutofill(u, p);
            return;
          }}
          function setVal(el, val) {{
            var proto = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
            if (proto && proto.set) proto.set.call(el, val);
            else el.value = val;
            el.dispatchEvent(new Event('input', {{ bubbles: true }}));
            el.dispatchEvent(new Event('change', {{ bubbles: true }}));
          }}
          var pw = document.querySelector('input[type="password"]');
          if (!pw) return;
          var scope = pw.form || document;
          var user = scope.querySelector('input[type="email"], input[autocomplete*="user"], input[type="text"]');
          if (user && u) setVal(user, u);
          if (p) setVal(pw, p);
        }})({}, {});"#,
        u, p
    )
}

pub fn build_find_in_page_js(query: &str, forward: bool) -> String {
    let q = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".to_string());
    let backwards = if forward { "false" } else { "true" };
    format!(
        r#"(function(q, back) {{
          try {{
            var postFind = function(payload) {{
              try {{
                if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) window.chrome.webview.postMessage(payload);
                else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) window.webkit.messageHandlers.moon.postMessage(payload);
              }} catch (_) {{}}
            }};
            if (!q) {{
              if (window.getSelection) window.getSelection().removeAllRanges();
              postFind(JSON.stringify({{ type: 'moon_find_result', query: '', total: 0, found: false }}));
              return;
            }}
            var found = window.find(q, false, back, true, false, false, false);
            var total = 0;
            try {{
              var txt = (document.body && document.body.innerText) ? document.body.innerText.toLowerCase() : '';
              var ql = q.toLowerCase();
              var idx = 0;
              while ((idx = txt.indexOf(ql, idx)) !== -1 && total < 999) {{
                total++;
                idx += ql.length;
              }}
            }} catch (_) {{}}
            postFind(JSON.stringify({{ type: 'moon_find_result', query: q, total: total, found: Boolean(found) }}));
          }} catch (_) {{}}
        }})({}, {});"#,
        q, backwards
    )
}

/// On-device page translation with the engine's built-in Translator API (no network service).
/// Reports progress via `moon_translate_status`; "unavailable" lets the UI offer the opt-in
/// online fallback. Model downloads need a click inside the page (browser user-activation rule).
pub fn translate_page_script(target_lang: &str) -> String {
    let tl: String = target_lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(12)
        .collect();
    let tl = if tl.is_empty() { "en".to_string() } else { tl };
    format!(
        r#"(async () => {{
  const TL = '{tl}';
  const post = (status, detail) => {{
    const s = JSON.stringify({{ type: 'moon_translate_status', status: status, detail: String(detail == null ? '' : detail) }});
    try {{
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) window.chrome.webview.postMessage(s);
      else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) window.webkit.messageHandlers.moon.postMessage(s);
    }} catch (e) {{}}
  }};
  try {{
    if (!('Translator' in self)) {{ post('unavailable', 'no-api'); return; }}
    let src = ((document.documentElement.lang || '').split('-')[0] || '').toLowerCase();
    if ('LanguageDetector' in self) {{
      try {{
        const det = await LanguageDetector.create();
        const sample = (document.body ? document.body.innerText : '').slice(0, 2000);
        const res = await det.detect(sample);
        if (res && res[0] && res[0].detectedLanguage && res[0].detectedLanguage !== 'und') src = res[0].detectedLanguage;
      }} catch (e) {{}}
    }}
    if (!src) src = 'en';
    if (src === TL.split('-')[0]) {{ post('same-language', src); return; }}
    const opts = {{ sourceLanguage: src, targetLanguage: TL }};
    const avail = await Translator.availability(opts);
    if (avail === 'unavailable') {{ post('unavailable', src); return; }}
    const run = async () => {{
      const tr = await Translator.create(Object.assign({{}}, opts, {{
        monitor(m) {{ m.addEventListener('downloadprogress', (e) => post('downloading', Math.round((e.loaded || 0) * 100))); }}
      }}));
      post('translating', src);
      const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'CODE', 'PRE', 'TEXTAREA', 'INPUT', 'SELECT', 'OPTION', 'SVG', 'MATH', 'KBD', 'SAMP']);
      const nodes = [];
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {{
        acceptNode(n) {{
          if (!n.nodeValue || n.nodeValue.trim().length < 2) return NodeFilter.FILTER_REJECT;
          let p = n.parentElement;
          while (p) {{
            if (SKIP.has(p.tagName) || p.isContentEditable || p.getAttribute('translate') === 'no') return NodeFilter.FILTER_REJECT;
            p = p.parentElement;
          }}
          return NodeFilter.FILTER_ACCEPT;
        }}
      }});
      while (walker.nextNode()) nodes.push(walker.currentNode);
      window.__moonTrOrig = window.__moonTrOrig || [];
      let i = 0;
      const worker = async () => {{
        while (i < nodes.length) {{
          const n = nodes[i++];
          const orig = n.nodeValue;
          try {{
            const lead = orig.match(/^\s*/)[0], trail = orig.match(/\s*$/)[0];
            const out = await tr.translate(orig.trim());
            if (out && n.isConnected) {{ window.__moonTrOrig.push([n, orig]); n.nodeValue = lead + out + trail; }}
          }} catch (e) {{}}
        }}
      }};
      await Promise.all([worker(), worker(), worker(), worker()]);
      document.documentElement.setAttribute('data-moon-translated', TL);
      post('done', src);
    }};
    if (avail === 'available') {{ await run(); return; }}
    // Model must be downloaded: browsers require a click inside the page to start it.
    const old = document.getElementById('__moon_tr_bar');
    if (old) old.remove();
    const bar = document.createElement('div');
    bar.id = '__moon_tr_bar';
    bar.setAttribute('style', 'all:initial;position:fixed;z-index:2147483647;top:12px;right:12px;background:#131726;color:#e6ebff;font:13px system-ui,sans-serif;padding:10px 12px;border-radius:10px;box-shadow:0 6px 24px rgba(0,0,0,.4);display:flex;gap:8px;align-items:center;');
    const label = document.createElement('span');
    label.textContent = 'Translate this page on your device (' + src + ' \u2192 ' + TL + ')';
    const go = document.createElement('button');
    go.textContent = 'Download language & translate';
    go.setAttribute('style', 'all:initial;cursor:pointer;background:#7c8cff;color:#0b0d14;font:600 12px system-ui,sans-serif;padding:6px 10px;border-radius:7px;');
    const x = document.createElement('button');
    x.textContent = '\u2715';
    x.setAttribute('style', 'all:initial;cursor:pointer;color:#8c96b8;font:13px system-ui,sans-serif;padding:4px;');
    x.onclick = () => bar.remove();
    go.onclick = async () => {{ go.disabled = true; go.textContent = 'Downloading\u2026'; try {{ await run(); }} catch (e) {{ post('error', e && e.message); }} bar.remove(); }};
    bar.append(label, go, x);
    document.documentElement.appendChild(bar);
    post('needs-download', src);
  }} catch (e) {{
    post('error', e && e.message);
  }}
}})();"#
    )
}


/// Cinema Lights-Off dimmer: zero DOM/CSS until user presses Alt+L or clicks the Cinema toolbar button.
pub const CINEMA_DIMMER_SCRIPT: &str = r#"
(function() {
  if (window.__moonCinemaInit) return;
  Object.defineProperty(window, '__moonCinemaInit', { value: true, writable: true, enumerable: false, configurable: true });
  function toggleCinema() {
    var existing = document.getElementById('__moon-cinema-backdrop');
    if (existing) {
      existing.remove();
      var prev = window.__moonCinemaTarget;
      if (prev && prev.el) {
        prev.el.style.position = prev.pos;
        prev.el.style.zIndex = prev.z;
        prev.el.style.boxShadow = prev.shadow;
      }
      window.__moonCinemaTarget = null;
      return false;
    }
    var vids = Array.prototype.slice.call(document.querySelectorAll('video')).filter(function(v) {
      var r = v.getBoundingClientRect();
      return r.width >= 160 && r.height >= 90;
    });
    vids.sort(function(a, b) {
      var ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect();
      return (rb.width * rb.height) - (ra.width * ra.height);
    });
    var target = vids[0] || null;
    if (target) {
      var p = target.closest('.html5-video-player, .video-player, [class*="player"], [id*="player"]');
      if (p) {
        var pr = p.getBoundingClientRect();
        if (pr.width >= 160 && pr.height >= 90 && pr.height < window.innerHeight * 0.98) target = p;
      }
    }
    var bd = document.createElement('div');
    bd.id = '__moon-cinema-backdrop';
    bd.setAttribute('style', 'position:fixed;inset:0;background:rgba(4,6,12,0.9);z-index:2147483640;cursor:pointer;transition:opacity 0.18s ease;');
    bd.title = 'Click or press Esc / Alt+L to turn lights back on';
    bd.addEventListener('click', function() { toggleCinema(); });
    document.documentElement.appendChild(bd);
    if (target) {
      window.__moonCinemaTarget = {
        el: target,
        pos: target.style.position,
        z: target.style.zIndex,
        shadow: target.style.boxShadow
      };
      var cs = getComputedStyle(target);
      if (cs.position === 'static') target.style.position = 'relative';
      target.style.zIndex = '2147483645';
      target.style.boxShadow = '0 0 60px rgba(0,0,0,0.95)';
    }
    return true;
  }
  Object.defineProperty(window, '__moonToggleCinema', { value: toggleCinema, writable: true, enumerable: false, configurable: true });
  window.addEventListener('keydown', function(e) {
    if (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'l' || e.key === 'L')) {
      e.preventDefault();
      toggleCinema();
    } else if (e.key === 'Escape' && document.getElementById('__moon-cinema-backdrop')) {
      toggleCinema();
    }
  }, true);
})();
"#;

/// On-demand Cinema Dimmer toggle (runs only when cinema_dimmer_enabled is true).
pub const CINEMA_DIMMER_TOGGLE_JS: &str = r#"
(function() {
  if (typeof window.__moonToggleCinema === 'function') { window.__moonToggleCinema(); return; }
  var existing = document.getElementById('__moon-cinema-backdrop');
  if (existing) { existing.click(); return; }
  var vids = Array.prototype.slice.call(document.querySelectorAll('video')).filter(function(v) { var r = v.getBoundingClientRect(); return r.width >= 160 && r.height >= 90; });
  vids.sort(function(a, b) { var ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect(); return (rb.width * rb.height) - (ra.width * ra.height); });
  var target = vids[0] || null;
  if (target) { var p = target.closest('.html5-video-player, .video-player, [class*="player"], [id*="player"]'); if (p) { var pr = p.getBoundingClientRect(); if (pr.width >= 160 && pr.height >= 90 && pr.height < window.innerHeight * 0.98) target = p; } }
  var bd = document.createElement('div');
  bd.id = '__moon-cinema-backdrop';
  bd.setAttribute('style', 'position:fixed;inset:0;background:rgba(4,6,12,0.9);z-index:2147483640;cursor:pointer;');
  bd.onclick = function() {
    bd.remove();
    if (window.__moonCinemaTarget && window.__moonCinemaTarget.el) {
      var t = window.__moonCinemaTarget; t.el.style.position = t.pos; t.el.style.zIndex = t.z; t.el.style.boxShadow = t.shadow;
    }
    window.__moonCinemaTarget = null;
  };
  document.documentElement.appendChild(bd);
  if (target) {
    window.__moonCinemaTarget = { el: target, pos: target.style.position, z: target.style.zIndex, shadow: target.style.boxShadow };
    if (getComputedStyle(target).position === 'static') target.style.position = 'relative';
    target.style.zIndex = '2147483645';
    target.style.boxShadow = '0 0 60px rgba(0,0,0,0.95)';
  }
})();
"#;

/// Per-tab Web Audio GainNode boost (100%-200%): attaches ZERO audio nodes until boosted >100%.
pub const AUDIO_BOOST_SCRIPT: &str = r#"
(function() {
  if (window.__moonAudioBoostInit) return;
  Object.defineProperty(window, '__moonAudioBoostInit', { value: true, writable: true, enumerable: false, configurable: true });
  var ctx = null;
  var map = new WeakMap();
  function setBoost(pct) {
    var v = Math.max(100, Math.min(200, Number(pct) || 100));
    var gainVal = v / 100;
    if (v <= 100 && !ctx) return;
    var Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return;
    if (!ctx) ctx = new Ctx();
    if (ctx.state === 'suspended') ctx.resume().catch(function() {});
    var els = document.querySelectorAll('video, audio');
    for (var i = 0; i < els.length; i++) {
      var el = els[i];
      try {
        var entry = map.get(el);
        if (!entry) {
          var src = ctx.createMediaElementSource(el);
          var g = ctx.createGain();
          src.connect(g);
          g.connect(ctx.destination);
          entry = { gain: g };
          map.set(el, entry);
        }
        entry.gain.gain.value = gainVal;
      } catch (_) {}
    }
  }
  Object.defineProperty(window, '__moonSetAudioBoost', { value: setBoost, writable: true, enumerable: false, configurable: true });
})();
"#;

/// Build on-demand Per-Tab Volume script (0..=200%).
/// Uses native media.volume for 0..=100% (ZERO AudioContext created) and Web Audio GainNode ONLY >100%.
pub fn build_tab_volume_js(percent: u32) -> String {
    let pct = percent.clamp(0, 200);
    format!(
        r#"(function() {{
  var pct = {pct};
  var els = document.querySelectorAll('video, audio');
  if (pct <= 100) {{
    var vol = pct / 100;
    for (var i = 0; i < els.length; i++) {{
      try {{
        els[i].volume = vol;
        if (window.__moonBoostMap) {{
          var e = window.__moonBoostMap.get(els[i]);
          if (e && e.gain) e.gain.gain.value = 1.0;
        }}
      }} catch (_) {{}}
    }}
    return;
  }}
  var Ctx = window.AudioContext || window.webkitAudioContext;
  if (!Ctx) return;
  if (!window.__moonBoostCtx) {{
    Object.defineProperty(window, '__moonBoostCtx', {{ value: new Ctx(), enumerable: false, configurable: true }});
    Object.defineProperty(window, '__moonBoostMap', {{ value: new WeakMap(), enumerable: false, configurable: true }});
  }}
  var ctx = window.__moonBoostCtx, map = window.__moonBoostMap;
  if (ctx.state === 'suspended') ctx.resume().catch(function() {{}});
  var gainVal = pct / 100;
  for (var i = 0; i < els.length; i++) {{
    try {{
      els[i].volume = 1.0;
      var e = map.get(els[i]);
      if (!e) {{
        var s = ctx.createMediaElementSource(els[i]);
        var g = ctx.createGain();
        s.connect(g); g.connect(ctx.destination);
        e = {{ gain: g }}; map.set(els[i], e);
      }}
      e.gain.gain.value = gainVal;
    }} catch (_) {{}}
  }}
}})();"#,
        pct = pct
    )
}

/// Build on-demand Audio Boost invocation (clamped 100..=200).
pub fn build_audio_boost_js(percent: u32) -> String {
    let pct = percent.clamp(100, 200);
    format!(
        r#"(function() {{
  if (typeof window.__moonSetAudioBoost === 'function') {{ window.__moonSetAudioBoost({pct}); return; }}
  if ({pct} <= 100) return;
  var Ctx = window.AudioContext || window.webkitAudioContext;
  if (!Ctx) return;
  if (!window.__moonBoostCtx) {{
    Object.defineProperty(window, '__moonBoostCtx', {{ value: new Ctx(), enumerable: false, configurable: true }});
    Object.defineProperty(window, '__moonBoostMap', {{ value: new WeakMap(), enumerable: false, configurable: true }});
  }}
  var ctx = window.__moonBoostCtx, map = window.__moonBoostMap;
  if (ctx.state === 'suspended') ctx.resume().catch(function() {{}});
  var els = document.querySelectorAll('video, audio');
  for (var i = 0; i < els.length; i++) {{
    try {{
      var e = map.get(els[i]);
      if (!e) {{
        var s = ctx.createMediaElementSource(els[i]);
        var g = ctx.createGain();
        s.connect(g); g.connect(ctx.destination);
        e = {{ gain: g }}; map.set(els[i], e);
      }}
      e.gain.gain.value = {pct} / 100;
    }} catch (_) {{}}
  }}
}})();"#,
        pct = pct
    )
}

/// Dark collapsible JSON formatter: exits immediately on non-JSON pages.
pub const JSON_FORMATTER_SCRIPT: &str = r#"
(function() {
  if (window.__moonJsonFmtInit) return;
  Object.defineProperty(window, '__moonJsonFmtInit', { value: true, writable: true, enumerable: false, configurable: true });
  function run() {
    var ct = (document.contentType || '').toLowerCase();
    var isJsonCt = ct.indexOf('json') !== -1;
    var isJsonUrl = /\.json(\?|$)/i.test(location.pathname || '');
    if (!isJsonCt && !isJsonUrl) return;
    var body = document.body;
    if (!body) return;
    var pre = body.children.length === 1 && body.firstElementChild && body.firstElementChild.tagName === 'PRE' ? body.firstElementChild : null;
    var raw = (pre ? pre.textContent : body.textContent || '').trim();
    if (!raw || raw.length > 4000000 || (raw[0] !== '{' && raw[0] !== '[')) return;
    var data;
    try { data = JSON.parse(raw); } catch (_) { return; }
    var pretty = JSON.stringify(data, null, 2);
    function esc(s) { return String(s).replace(/[&<>"]/g, function(c) { return ({ "&":"&amp;","<":"&lt;",">":"&gt;","\"":"&quot;" })[c]; }); }
    function renderNode(val, key, depth) {
      var kHtml = key !== null ? '<span class="mj-k">"' + esc(key) + '"</span><span class="mj-p">: </span>' : '';
      if (val === null) return '<div class="mj-line">' + kHtml + '<span class="mj-null">null</span></div>';
      var t = typeof val;
      if (t === 'string') return '<div class="mj-line">' + kHtml + '<span class="mj-str">"' + esc(val) + '"</span></div>';
      if (t === 'number') return '<div class="mj-line">' + kHtml + '<span class="mj-num">' + val + '</span></div>';
      if (t === 'boolean') return '<div class="mj-line">' + kHtml + '<span class="mj-bool">' + val + '</span></div>';
      var isArr = Array.isArray(val);
      var keys = isArr ? val : Object.keys(val);
      var len = keys.length;
      if (len === 0) return '<div class="mj-line">' + kHtml + '<span class="mj-p">' + (isArr ? '[]' : '{}') + '</span></div>';
      var openAttr = depth < 2 ? ' open' : '';
      var out = '<details class="mj-branch"' + openAttr + '><summary>' + kHtml + '<span class="mj-p">' + (isArr ? '[' : '{') + '</span> <span class="mj-meta">' + len + (isArr ? ' items' : ' keys') + '</span></summary><div class="mj-kids">';
      if (isArr) {
        for (var i = 0; i < len; i++) out += renderNode(val[i], null, depth + 1);
      } else {
        for (var j = 0; j < len; j++) out += renderNode(val[keys[j]], keys[j], depth + 1);
      }
      out += '</div><div class="mj-close">' + (isArr ? ']' : '}') + '</div></details>';
      return out;
    }
    var st = document.createElement('style');
    st.textContent = 'html,body{margin:0;padding:0;background:#0b0e17;color:#e4e8f7;font:13px/1.55 ui-monospace,SFMono-Regular,Consolas,monospace;}#mj-bar{position:sticky;top:0;z-index:10;display:flex;align-items:center;gap:8px;padding:10px 16px;background:#111524;border-bottom:1px solid #222942;font-family:system-ui,sans-serif;}#mj-bar button{background:#1b2238;color:#e4e8f7;border:1px solid #2d3759;border-radius:7px;padding:5px 11px;font-size:12px;cursor:pointer;}#mj-bar button:hover{border-color:#7c8cff;}#mj-tree,#mj-raw{padding:14px 18px;margin:0;}.mj-branch summary{cursor:pointer;list-style:none;}.mj-branch summary::-webkit-details-marker{display:none;}.mj-branch summary::before{content:"▸ ";color:#7c8cff;}.mj-branch[open]>summary::before{content:"▾ ";}.mj-kids{padding-left:18px;border-left:1px solid #1e253d;margin-left:4px;}.mj-k{color:#8fb3ff;}.mj-str{color:#8ce99a;}.mj-num{color:#ffd43b;}.mj-bool{color:#ff922b;}.mj-null{color:#9ca3af;font-style:italic;}.mj-p,.mj-close{color:#8c96b8;}.mj-meta{color:#6b7594;font-size:11px;}';
    document.head.appendChild(st);
    body.innerHTML = '<div id="mj-bar"><strong style="font-size:13px;">JSON Formatter</strong><span style="color:#8c96b8;font-size:12px;">' + pretty.length.toLocaleString() + ' chars</span><button id="mj-copy" style="margin-left:auto;">Copy JSON</button><button id="mj-toggle">Raw</button></div><div id="mj-tree">' + renderNode(data, null, 0) + '</div><pre id="mj-raw" style="display:none;white-space:pre-wrap;"></pre>';
    var rawEl = document.getElementById('mj-raw');
    rawEl.textContent = pretty;
    var treeEl = document.getElementById('mj-tree');
    var copyBtn = document.getElementById('mj-copy');
    copyBtn.onclick = function() {
      navigator.clipboard.writeText(pretty).then(function() { copyBtn.textContent = 'Copied ✓'; setTimeout(function() { copyBtn.textContent = 'Copy JSON'; }, 1400); }).catch(function() {});
    };
    var togBtn = document.getElementById('mj-toggle');
    togBtn.onclick = function() {
      var showRaw = rawEl.style.display === 'none';
      rawEl.style.display = showRaw ? 'block' : 'none';
      treeEl.style.display = showRaw ? 'none' : 'block';
      togBtn.textContent = showRaw ? 'Tree' : 'Raw';
    };
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run, { once: true });
  else run();
})();
"#;

/// On-demand Copy Page as Markdown (runs only when user invokes it and quick_copy_markdown_enabled is true).
pub const COPY_PAGE_MARKDOWN_JS: &str = r#"
(function() {
  function toast(msg) {
    var t = document.createElement('div');
    t.textContent = msg;
    t.setAttribute('style', 'position:fixed;bottom:18px;right:18px;z-index:2147483647;background:#131726;color:#e6ebff;border:1px solid #7c8cff;padding:9px 14px;border-radius:9px;font:600 12.5px system-ui,sans-serif;box-shadow:0 8px 28px rgba(0,0,0,0.45);');
    document.documentElement.appendChild(t);
    setTimeout(function() { t.remove(); }, 1800);
  }
  var root = document.querySelector('article, main, [role="main"]') || document.body;
  var lines = ['# ' + (document.title || location.hostname), '', 'Source: ' + location.href, ''];
  var skip = { SCRIPT:1, STYLE:1, NOSCRIPT:1, NAV:1, FOOTER:1, ASIDE:1, SVG:1, IFRAME:1 };
  function walk(node) {
    if (!node || node.nodeType !== 1 || skip[node.tagName]) return;
    var tag = node.tagName;
    if (/^H[1-6]$/.test(tag)) {
      var txt = (node.innerText || '').trim();
      if (txt) lines.push('#'.repeat(+tag[1]) + ' ' + txt, '');
      return;
    }
    if (tag === 'PRE') {
      var code = (node.innerText || '').trim();
      if (code) lines.push('```\n' + code + '\n```', '');
      return;
    }
    if (tag === 'LI') {
      var li = (node.innerText || '').trim().replace(/\s+/g, ' ');
      if (li) lines.push('- ' + li);
      return;
    }
    if (tag === 'P' || tag === 'BLOCKQUOTE') {
      var p = (node.innerText || '').trim().replace(/\s+/g, ' ');
      if (p) lines.push((tag === 'BLOCKQUOTE' ? '> ' : '') + p, '');
      return;
    }
    for (var i = 0; i < node.children.length; i++) walk(node.children[i]);
  }
  walk(root);
  var md = lines.join('\n').replace(/\n{3,}/g, '\n\n').trim();
  if (md.length < 40 && root) md = '# ' + (document.title || '') + '\n\nSource: ' + location.href + '\n\n' + (root.innerText || '').trim();
  function fallbackCopy(text) {
    var ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed'; ta.style.opacity = '0';
    document.body.appendChild(ta); ta.select();
    try { document.execCommand('copy'); toast('Copied page as Markdown ✓'); } catch (_) { toast('Copy failed'); }
    ta.remove();
  }
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(md).then(function() { toast('Copied page as Markdown ✓'); }).catch(function() { fallbackCopy(md); });
  } else {
    fallbackCopy(md);
  }
})();
"#;

/// Put back the original text after an on-device translation.
pub const RESTORE_TRANSLATION_SCRIPT: &str = r#"(() => {
  const list = window.__moonTrOrig || [];
  for (const [n, orig] of list) { try { n.nodeValue = orig; } catch (e) {} }
  window.__moonTrOrig = [];
  document.documentElement.removeAttribute('data-moon-translated');
})();"#;

#[cfg(test)]
mod verify_exemption_tests {
    use super::build_document_start_script;

    #[test]
    fn ghost_flag_is_set_before_the_verification_check() {
        let js = build_document_start_script(1, true, true, true, true, true, true, &[], &[]);
        let ghost = js.find("var IS_GHOST = true;").expect("ghost flag");
        let verify = js.find("var VERIFY = !IS_GHOST").expect("verify check");
        assert!(ghost < verify, "IS_GHOST must be initialised before VERIFY reads it");
        assert!(js.contains("if (IS_GHOST) return false;"));
        assert!(!js.contains("_cf_chl_opt"), "page globals must not switch defenses off");
    }
}
/// Translate the selected text on-device and show the result in a small in-page card.
pub fn translate_selection_script(target_lang: &str, text: &str) -> String {
    let tl: String = target_lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(12)
        .collect();
    let tl = if tl.is_empty() { "en".to_string() } else { tl };
    let text_json = serde_json::to_string(&text.chars().take(2000).collect::<String>()).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(async () => {{
  const TL = '{tl}';
  const TEXT = {text_json};
  const post = (status, detail) => {{
    const s = JSON.stringify({{ type: 'moon_selection_translated', status: status, detail: String(detail == null ? '' : detail) }});
    try {{
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) window.chrome.webview.postMessage(s);
      else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon) window.webkit.messageHandlers.moon.postMessage(s);
    }} catch (e) {{}}
  }};
  const show = (title, body) => {{
    const old = document.getElementById('__moon_sel_tr');
    if (old) old.remove();
    const card = document.createElement('div');
    card.id = '__moon_sel_tr';
    card.setAttribute('style', 'all:initial;position:fixed;z-index:2147483647;bottom:16px;right:16px;max-width:420px;background:#15141f;color:#e8e6f5;font:14px system-ui,sans-serif;padding:12px 14px;border-radius:12px;border:1px solid rgba(255,255,255,.1);box-shadow:0 10px 30px rgba(0,0,0,.45);');
    const h = document.createElement('div');
    h.textContent = title;
    h.setAttribute('style', 'all:initial;display:block;color:#a9a6c4;font:600 11px system-ui,sans-serif;margin-bottom:6px;text-transform:uppercase;letter-spacing:.04em;');
    const b = document.createElement('div');
    b.textContent = body;
    b.setAttribute('style', 'all:initial;display:block;color:#e8e6f5;font:14px/1.45 system-ui,sans-serif;white-space:pre-wrap;');
    const x = document.createElement('button');
    x.textContent = '\u2715';
    x.setAttribute('style', 'all:initial;position:absolute;top:6px;right:8px;cursor:pointer;color:#8c96b8;font:13px system-ui,sans-serif;');
    x.onclick = () => card.remove();
    card.append(h, b, x);
    (document.body || document.documentElement).appendChild(card);
    setTimeout(() => card.remove(), 20000);
  }};
  try {{
    if (!TEXT.trim()) return;
    if (!('Translator' in self)) {{ post('unavailable', 'no-api'); return; }}
    let src = ((document.documentElement.lang || '').split('-')[0] || '').toLowerCase();
    if ('LanguageDetector' in self) {{
      try {{
        const det = await LanguageDetector.create();
        const res = await det.detect(TEXT.slice(0, 2000));
        if (res && res[0] && res[0].detectedLanguage && res[0].detectedLanguage !== 'und') src = res[0].detectedLanguage;
      }} catch (e) {{}}
    }}
    if (!src) src = 'en';
    const opts = {{ sourceLanguage: src, targetLanguage: TL }};
    const avail = await Translator.availability(opts);
    if (avail === 'unavailable') {{ post('unavailable', src); return; }}
    const run = async () => {{
      const tr = await Translator.create(opts);
      const out = await tr.translate(TEXT);
      show('Translation (' + src + ' \u2192 ' + TL + ')', out);
      post('done', out);
    }};
    if (avail === 'available') {{ await run(); return; }}
    const bar = document.createElement('div');
    bar.setAttribute('style', 'all:initial;position:fixed;z-index:2147483647;bottom:16px;right:16px;background:#15141f;color:#e8e6f5;font:13px system-ui,sans-serif;padding:10px 12px;border-radius:10px;display:flex;gap:8px;align-items:center;');
    const go = document.createElement('button');
    go.textContent = 'Download language & translate selection';
    go.setAttribute('style', 'all:initial;cursor:pointer;background:#7c8cff;color:#0b0d14;font:600 12px system-ui,sans-serif;padding:6px 10px;border-radius:7px;');
    go.onclick = async () => {{ bar.remove(); try {{ await run(); }} catch (e) {{ post('error', e && e.message); }} }};
    bar.append(go);
    (document.body || document.documentElement).appendChild(bar);
    post('needs-download', src);
  }} catch (e) {{
    post('error', e && e.message);
  }}
}})();"#
    )
}

#[cfg(test)]
mod cosmetic_security_tests {
    use super::*;

    #[test]
    fn reader_mode_script_includes_theme_spacing_and_progress() {
        let js = build_reader_mode_js("#7c8cff", 18, "medium", "serif", "sepia", "relaxed");
        assert!(js.contains("curTheme = \"sepia\""));
        assert!(js.contains("curSpacing = \"relaxed\""));
        assert!(js.contains("moon-reader-progress"));
        assert!(js.contains("min read"));
        let fallback = build_reader_mode_js("#7c8cff", 18, "medium", "serif", "neon", "wide");
        assert!(fallback.contains("curTheme = \"night\""));
        assert!(fallback.contains("curSpacing = \"normal\""));
    }

    #[test]
    fn cosmetic_selector_rejects_css_injection() {
        assert_eq!(sanitize_cosmetic_selector(".ad-banner > div#promo"), Some(".ad-banner > div#promo".to_string()));
        assert!(sanitize_cosmetic_selector("body{} @import url(https://evil.test/x.css)").is_none());
        assert!(sanitize_cosmetic_selector("div; color: red").is_none());
        assert!(sanitize_cosmetic_selector("div</style><script>alert(1)</script>").is_none());
        assert!(sanitize_cosmetic_selector("div { background: url(https://evil.test) }").is_none());
        assert!(sanitize_cosmetic_selector("").is_none());
        assert!(sanitize_cosmetic_selector(&"a".repeat(300)).is_none());
        let js = build_custom_cosmetic_inject_js(&[
            "body{} @import url(https://evil.test)".to_string(),
            ".safe-banner".to_string(),
        ]);
        assert!(js.contains(".safe-banner"));
        assert!(!js.contains("@import"));
    }

    #[test]
    fn find_in_page_reports_results_on_both_page_bridges() {
        let js = build_find_in_page_js("moon", true);
        assert!(js.contains("chrome.webview.postMessage"));
        assert!(js.contains("webkit.messageHandlers.moon.postMessage"));
        assert!(js.contains("moon_find_result"));
        assert!(!js.contains("window.chrome.webview.postMessage(JSON.stringify"));
    }
}

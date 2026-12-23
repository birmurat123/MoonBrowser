package com.moonbrowser.android.web

import org.json.JSONArray
import org.json.JSONObject

object BrowserScripts {

    fun buildPrivacyShieldScript(
        sessionSeed: Int,
        fpOn: Boolean,
        cookieOn: Boolean,
        stripOn: Boolean,
        ampOn: Boolean,
        disabledDomains: Set<String> = emptySet(),
        webrtcAllowedDomains: Set<String> = emptySet(),
        isGhost: Boolean = false
    ): String {
        val disabledJson = if (isGhost) "[]" else JSONArray(disabledDomains.toList()).toString()
        val webrtcJson = if (isGhost) "[]" else JSONArray(webrtcAllowedDomains.toList()).toString()
        return """
        (function() {
          if (window.__moonPrivacyInit) return;
          window.__moonPrivacyInit = true;
          var SEED = ${sessionSeed.toUInt()};
          var IS_GHOST = $isGhost;
          var FP_ON = ${if (isGhost) true else fpOn};
          var COOKIE_ON = $cookieOn;
          var STRIP_ON = $stripOn;
          var AMP_ON = $ampOn;
          var DISABLED_HOSTS = $disabledJson;
          var WEBRTC_ALLOWED = $webrtcJson;

          function getSiteHost(win) {
            try {
              var th = win.top && win.top.location && win.top.location.hostname;
              if (th) return th.toLowerCase();
            } catch (_) {}
            try {
              if (win.location && win.location.hostname) return win.location.hostname.toLowerCase();
            } catch (_) {}
            return 'local';
          }

          function hostInList(host, list) {
            if (!host || !list || !list.length) return false;
            for (var i = 0; i < list.length; i++) {
              var d = list[i];
              if (host === d || host.endsWith('.' + d)) return true;
            }
            return false;
          }

          var GENERIC_FONTS = {
            'serif':1,'sans-serif':1,'monospace':1,'cursive':1,'fantasy':1,
            'system-ui':1,'ui-serif':1,'ui-sans-serif':1,'ui-monospace':1,'ui-rounded':1,
            'emoji':1,'math':1,'fangsong':1,'inherit':1,'initial':1,'unset':1,'revert':1
          };

          function protectWindow(win) {
            if (!win || win.__moonWinProtected) return;
            try { win.__moonWinProtected = true; } catch (_) { return; }

            var siteHost = getSiteHost(win);
            var siteDisabled = hostInList(siteHost, DISABLED_HOSTS);
            var webrtcAllowed = siteDisabled || hostInList(siteHost, WEBRTC_ALLOWED);

            // 1. Sec-GPC ONLY (omit DNT to avoid fingerprint entropy)
            if (!siteDisabled) {
              try {
                Object.defineProperty(win.navigator, 'globalPrivacyControl', { configurable: true, get: function() { return true; } });
              } catch (_) {}
            }

            // 2. Block unpartitioned third-party Storage Access API
            if (!siteDisabled) {
              try {
                var DP = win.Document && win.Document.prototype;
                if (DP) {
                  DP.hasStorageAccess = function() { return Promise.resolve(false); };
                  DP.requestStorageAccess = function() { return Promise.reject(new win.DOMException('Storage access blocked by Moon Shield', 'NotAllowedError')); };
                  if ('requestStorageAccessFor' in DP) {
                    DP.requestStorageAccessFor = function() { return Promise.reject(new win.DOMException('Storage access blocked by Moon Shield', 'NotAllowedError')); };
                  }
                }
              } catch (_) {}
            }

            // 3. Full WebRTC IP leak guard (blocks BOTH local AND public IP leaks by default)
            if (!webrtcAllowed) {
              try {
                var sanitizeCfg = function(cfg) {
                  var out = cfg && typeof cfg === 'object' ? Object.assign({}, cfg) : {};
                  out.iceTransportPolicy = 'relay';
                  out.iceCandidatePoolSize = 0;
                  if (IS_GHOST) { out.iceServers = []; return out; }
                  if (Array.isArray(out.iceServers)) {
                    var kept = [];
                    for (var i = 0; i < out.iceServers.length; i++) {
                      var srv = out.iceServers[i];
                      if (!srv) continue;
                      var urls = Array.isArray(srv.urls) ? srv.urls : (srv.urls ? [srv.urls] : (srv.url ? [srv.url] : []));
                      var turnOnly = urls.filter(function(u) { return typeof u === 'string' && /^turns?:/i.test(u.trim()); });
                      if (turnOnly.length) kept.push(Object.assign({}, srv, { urls: turnOnly }));
                    }
                    out.iceServers = kept;
                  } else {
                    out.iceServers = [];
                  }
                  return out;
                };
                var sanitizeSdp = function(sdp) {
                  if (typeof sdp !== 'string' || !sdp) return sdp;
                  return sdp.split(/\r?\n/).filter(function(line) {
                    return line.indexOf('a=candidate:') !== 0 || line.indexOf('typ relay') >= 0;
                  }).map(function(line) {
                    if (line.indexOf('c=IN IP4 ') === 0) return 'c=IN IP4 0.0.0.0';
                    if (line.indexOf('c=IN IP6 ') === 0) return 'c=IN IP6 ::';
                    return line;
                  }).join('\r\n');
                };
                var sanitizeDesc = function(desc) {
                  if (!desc || typeof desc.sdp !== 'string') return desc;
                  var clean = sanitizeSdp(desc.sdp);
                  if (clean === desc.sdp) return desc;
                  try { return new win.RTCSessionDescription({ type: desc.type, sdp: clean }); }
                  catch (_) { return { type: desc.type, sdp: clean }; }
                };
                ['RTCPeerConnection', 'webkitRTCPeerConnection'].forEach(function(propName) {
                  var OrigRTC = win[propName];
                  if (!OrigRTC || OrigRTC.__moonWrapped) return;
                  var proto = OrigRTC.prototype;
                  if (proto && !proto.__moonPatched) {
                    proto.__moonPatched = true;
                    var oAdd = proto.addEventListener;
                    if (oAdd) {
                      proto.addEventListener = function(type, fn, opts) {
                        if (type === 'icecandidate' && typeof fn === 'function') {
                          return oAdd.call(this, type, function(ev) {
                            if (ev && ev.candidate && ev.candidate.candidate && ev.candidate.candidate.indexOf('typ relay') < 0) return;
                            return fn.call(this, ev);
                          }, opts);
                        }
                        return oAdd.call(this, type, fn, opts);
                      };
                    }
                    var iceD = Object.getOwnPropertyDescriptor(proto, 'onicecandidate');
                    if (iceD && iceD.set) {
                      Object.defineProperty(proto, 'onicecandidate', {
                        configurable: true,
                        get: iceD.get,
                        set: function(fn) {
                          if (typeof fn !== 'function') return iceD.set.call(this, fn);
                          return iceD.set.call(this, function(ev) {
                            if (ev && ev.candidate && ev.candidate.candidate && ev.candidate.candidate.indexOf('typ relay') < 0) return;
                            return fn.call(this, ev);
                          });
                        }
                      });
                    }
                    if (proto.setConfiguration) {
                      var oSC = proto.setConfiguration;
                      proto.setConfiguration = function(c) { return oSC.call(this, sanitizeCfg(c)); };
                    }
                    ['createOffer', 'createAnswer'].forEach(function(m) {
                      var om = proto[m];
                      if (typeof om === 'function') {
                        proto[m] = function() {
                          var p = om.apply(this, arguments);
                          return (p && typeof p.then === 'function') ? p.then(sanitizeDesc) : p;
                        };
                      }
                    });
                    ['localDescription', 'currentLocalDescription', 'pendingLocalDescription'].forEach(function(p) {
                      var d = Object.getOwnPropertyDescriptor(proto, p);
                      if (d && d.get) {
                        Object.defineProperty(proto, p, { configurable: true, get: function() { return sanitizeDesc(d.get.call(this)); } });
                      }
                    });
                  }
                  var WrappedRTC = function RTCPeerConnection(cfg, constraints) {
                    var safeCfg = sanitizeCfg(cfg);
                    return arguments.length > 1 ? new OrigRTC(safeCfg, constraints) : new OrigRTC(safeCfg);
                  };
                  WrappedRTC.prototype = OrigRTC.prototype;
                  try { Object.setPrototypeOf(WrappedRTC, OrigRTC); } catch (_) {}
                  WrappedRTC.__moonWrapped = true;
                  try { Object.defineProperty(win, propName, { configurable: true, writable: true, value: WrappedRTC }); } catch (_) {}
                });
              } catch (_) {}
            }

            // 4. Deterministic session+site fingerprinting farbling
            if (FP_ON && !siteDisabled) {
              var h = SEED >>> 0;
              for (var i = 0; i < siteHost.length; i++) h = Math.imul(h ^ siteHost.charCodeAt(i), 2654435761) >>> 0;
              function nextRand(salt) {
                var t = (h ^ Math.imul(salt | 0, 0x9e3779b9)) >>> 0;
                t = Math.imul(t ^ (t >>> 15), t | 1);
                t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
                return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
              }
              var seen = Object.create(null);
              function noteFp(api) {
                if (seen[api]) return;
                seen[api] = true;
                try { if (window.MoonVaultBridge) window.MoonVaultBridge.onFingerprintBlocked(api); } catch (_) {}
              }
              try {
                Object.defineProperty(win.navigator, 'hardwareConcurrency', { configurable: true, get: function() { noteFp('hardware'); return 8; } });
                Object.defineProperty(win.navigator, 'deviceMemory', { configurable: true, get: function() { noteFp('memory'); return 8; } });
              } catch (_) {}

              function farblePixels(data, tag) {
                if (!data || data.length < 4) return 0;
                var nPix = data.length >> 2;
                var stride = Math.max(1, Math.floor(nPix / 192));
                var touched = 0;
                for (var p = (h % stride); p < nPix && touched < 24; p += stride) {
                  var idx = p << 2;
                  if (data[idx + 3] > 0) {
                    var ch = ((h + p + tag) % 3);
                    var v = data[idx + ch];
                    var delta = nextRand(p + tag) > 0.5 ? 1 : -1;
                    if (v === 0) delta = 1; else if (v === 255) delta = -1;
                    data[idx + ch] = v + delta;
                    touched++;
                  }
                }
                if (touched === 0) {
                  var limit = Math.min(nPix, 8192);
                  for (var q = 0; q < limit && touched < 8; q++) {
                    var qi = q << 2;
                    if (data[qi + 3] > 0) {
                      var v2 = data[qi];
                      data[qi] = v2 === 255 ? 254 : (v2 === 0 ? 1 : v2 + (nextRand(q + tag) > 0.5 ? 1 : -1));
                      touched++;
                    }
                  }
                }
                return touched;
              }

              function isFingerprintablePixels(data) {
                if (!data || data.length < 256) return false;
                var nPix = data.length >> 2;
                var stride = Math.max(1, Math.floor(nPix / 64));
                var r0 = -1, g0 = -1, b0 = -1, a0 = -1;
                for (var p = 0; p < nPix; p += stride) {
                  var idx = p << 2;
                  var a = data[idx + 3];
                  if (a === 0) continue;
                  var r = data[idx], g = data[idx + 1], b = data[idx + 2];
                  if (r0 === -1) { r0 = r; g0 = g; b0 = b; a0 = a; }
                  else if (r !== r0 || g !== g0 || b !== b0 || a !== a0) return true;
                }
                return false;
              }

              // Canvas 2D + WebGL canvas + OffscreenCanvas
              try {
                var C2D = win.CanvasRenderingContext2D && win.CanvasRenderingContext2D.prototype;
                var oGID = C2D && C2D.getImageData;
                if (C2D && oGID) {
                  C2D.getImageData = function() {
                    var img = oGID.apply(this, arguments);
                    if (img && img.data && isFingerprintablePixels(img.data)) { noteFp('canvas'); farblePixels(img.data, 17); }
                    return img;
                  };
                }
                function farbleClone(canvas) {
                  try {
                    var w = canvas.width | 0, ch = canvas.height | 0;
                    if (w <= 0 || ch <= 0 || w * ch > 2500000) return canvas;
                    var clone = win.document.createElement('canvas');
                    clone.width = w; clone.height = ch;
                    var cctx = clone.getContext('2d');
                    if (!cctx) return canvas;
                    cctx.drawImage(canvas, 0, 0);
                    var img = oGID.call(cctx, 0, 0, w, ch);
                    if (img && img.data && farblePixels(img.data, 91) > 0) { cctx.putImageData(img, 0, 0); return clone; }
                    return canvas;
                  } catch (_) { return canvas; }
                }
                var HCE = win.HTMLCanvasElement && win.HTMLCanvasElement.prototype;
                if (HCE) {
                  var oTDU = HCE.toDataURL;
                  HCE.toDataURL = function() { noteFp('canvas'); return oTDU.apply(farbleClone(this), arguments); };
                  var oTB = HCE.toBlob;
                  HCE.toBlob = function() { noteFp('canvas'); return oTB.apply(farbleClone(this), arguments); };
                }
                if (win.OffscreenCanvasRenderingContext2D && win.OffscreenCanvasRenderingContext2D.prototype.getImageData) {
                  var oOGID = win.OffscreenCanvasRenderingContext2D.prototype.getImageData;
                  win.OffscreenCanvasRenderingContext2D.prototype.getImageData = function() {
                    var img = oOGID.apply(this, arguments);
                    if (img && img.data && isFingerprintablePixels(img.data)) { noteFp('canvas'); farblePixels(img.data, 29); }
                    return img;
                  };
                }
              } catch (_) {}

              // WebGL common real mobile GPU + readPixels farbling
              try {
                var patchGl = function(p) {
                  if (!p || p.__moonGlPatched) return;
                  p.__moonGlPatched = true;
                  var oGP = p.getParameter;
                  if (oGP) p.getParameter = function(n) {
                    if (n === 37445) { noteFp('webgl'); return 'Google Inc. (Qualcomm)'; }
                    if (n === 37446) { noteFp('webgl'); return 'ANGLE (Qualcomm, Adreno (TM) 650, OpenGL ES 3.2)'; }
                    return oGP.apply(this, arguments);
                  };
                  var oRP = p.readPixels;
                  if (oRP) p.readPixels = function(x, y, w, h2, f, t, pixels) {
                    var r = oRP.apply(this, arguments);
                    try {
                      if (pixels && pixels.length >= 4 && (pixels instanceof win.Uint8Array || pixels instanceof win.Uint8ClampedArray)) {
                        noteFp('webgl');
                        farblePixels(pixels, 311);
                      }
                    } catch (_) {}
                    return r;
                  };
                };
                patchGl(win.WebGLRenderingContext && win.WebGLRenderingContext.prototype);
                patchGl(win.WebGL2RenderingContext && win.WebGL2RenderingContext.prototype);
              } catch (_) {}

              // AudioContext farbling (full buffer)
              try {
                function audioDelta(idx, tag) {
                  var d = (nextRand(idx + tag) - 0.5) * 2e-6;
                  if (Math.abs(d) < 1.5e-7) d = d >= 0 ? 2.5e-7 : -2.5e-7;
                  return d;
                }
                if (win.AudioBuffer && win.AudioBuffer.prototype) {
                  var oGCD = win.AudioBuffer.prototype.getChannelData;
                  if (oGCD) {
                    win.AudioBuffer.prototype.getChannelData = function() {
                      var d = oGCD.apply(this, arguments);
                      if (d && d.length > 0 && !d.__moonFarbled) {
                        noteFp('audio');
                        var phase = (h % 13);
                        for (var k = phase; k < d.length; k += 13) d[k] += audioDelta(k, 503);
                        try { Object.defineProperty(d, '__moonFarbled', { value: true }); } catch (_) {}
                      }
                      return d;
                    };
                  }
                  var oCFC = win.AudioBuffer.prototype.copyFromChannel;
                  if (oCFC) {
                    win.AudioBuffer.prototype.copyFromChannel = function(dest, ch, start) {
                      var r = oCFC.apply(this, arguments);
                      if (dest && dest.length > 0) {
                        noteFp('audio');
                        var off = start | 0, phase = (h % 13);
                        for (var k = 0; k < dest.length; k++) {
                          if (((off + k) % 13) === phase) dest[k] += audioDelta(off + k, 503);
                        }
                      }
                      return r;
                    };
                  }
                }
                ['OfflineAudioContext', 'webkitOfflineAudioContext'].forEach(function(nm) {
                  var C = win[nm];
                  if (C && C.prototype && C.prototype.startRendering && !C.prototype.__moonAud) {
                    C.prototype.__moonAud = true;
                    var oSR = C.prototype.startRendering;
                    C.prototype.startRendering = function() {
                      var p = oSR.apply(this, arguments);
                      return (p && typeof p.then === 'function') ? p.then(function(buf) {
                        try { if (buf && buf.numberOfChannels > 0) buf.getChannelData(0); } catch (_) {}
                        return buf;
                      }) : p;
                    };
                  }
                });
              } catch (_) {}

              // Font enumeration defense
              try {
                var isWebFont = function(fam) {
                  try {
                    var fonts = win.document && win.document.fonts;
                    if (!fonts || !fonts.size) return false;
                    var found = false;
                    fonts.forEach(function(f) {
                      if (!found && (f.family || '').replace(/^['"]+|['"]+$/g, '').trim().toLowerCase() === fam) found = true;
                    });
                    return found;
                  } catch (_) { return false; }
                };
                var sanitizeFF = function(raw) {
                  if (typeof raw !== 'string' || !raw) return raw;
                  var parts = raw.split(','), kept = [], stripped = false;
                  for (var i = 0; i < parts.length; i++) {
                    var p = parts[i].trim();
                    if (!p) continue;
                    var c = p.replace(/^['"]+|['"]+$/g, '').trim().toLowerCase();
                    if (GENERIC_FONTS[c] || isWebFont(c)) kept.push(p);
                    else stripped = true;
                  }
                  if (!stripped) return raw;
                  noteFp('fonts');
                  return kept.length ? kept.join(', ') : 'sans-serif';
                };
                var patchStyleProto = function(CssP) {
                  if (!CssP || CssP.__moonFontPatched) return;
                  CssP.__moonFontPatched = true;
                  var oSP = CssP.setProperty;
                  var oGP = CssP.getPropertyValue;
                  if (oSP) {
                    var ffD = Object.getOwnPropertyDescriptor(CssP, 'fontFamily');
                    var ffG = (ffD && ffD.get) ? ffD.get : (oGP ? function() { return oGP.call(this, 'font-family'); } : undefined);
                    var ffS = (ffD && ffD.set)
                      ? function(v) { return ffD.set.call(this, sanitizeFF(v)); }
                      : function(v) { return oSP.call(this, 'font-family', sanitizeFF(v)); };
                    try { Object.defineProperty(CssP, 'fontFamily', { configurable: true, get: ffG, set: ffS }); } catch (_) {}
                  }
                };
                patchStyleProto(win.CSSStyleProperties && win.CSSStyleProperties.prototype);
                patchStyleProto(win.CSSStyleDeclaration && win.CSSStyleDeclaration.prototype);
              } catch (_) {}
            }

            // 4b. Ghost-ONLY Timezone (America/New_York) & Locale (en-US) spoof (normal tabs untouched)
            if (IS_GHOST) {
              try {
                var GHOST_TZ = 'America/New_York';
                var GHOST_LOC = 'en-US';
                var GHOST_LANGS = Object.freeze(['en-US', 'en']);
                try {
                  if (win.navigator.language !== GHOST_LOC) {
                    Object.defineProperty(win.navigator, 'language', { configurable: true, get: function() { return GHOST_LOC; } });
                  }
                  var curLangs = win.navigator.languages;
                  if (!curLangs || curLangs.length !== 2 || curLangs[0] !== 'en-US' || curLangs[1] !== 'en') {
                    Object.defineProperty(win.navigator, 'languages', { configurable: true, get: function() { return GHOST_LANGS; } });
                  }
                } catch (_) {}

                var OrigDTF = win.Intl && win.Intl.DateTimeFormat;
                var nativeRo = OrigDTF ? new OrigDTF().resolvedOptions() : null;
                var needTzPatch = !nativeRo || nativeRo.timeZone !== GHOST_TZ;
                var needLocPatch = !nativeRo || nativeRo.locale !== GHOST_LOC;

                if (OrigDTF && (needTzPatch || needLocPatch) && !OrigDTF.__moonTzWrapped) {
                  var nyPartsFmt = new OrigDTF(GHOST_LOC, {
                    timeZone: GHOST_TZ,
                    year: 'numeric', month: '2-digit', day: '2-digit',
                    hour: '2-digit', minute: '2-digit', second: '2-digit',
                    hourCycle: 'h23'
                  });
                  var nyTzNameFmt = new OrigDTF(GHOST_LOC, {
                    timeZone: GHOST_TZ,
                    timeZoneName: 'long'
                  });
                  var getNyParts = function(ms) {
                    var d = new win.Date(ms);
                    var parts = nyPartsFmt.formatToParts(d);
                    var m = {};
                    for (var i = 0; i < parts.length; i++) m[parts[i].type] = parts[i].value;
                    var y = +m.year, mo = +m.month, da = +m.day;
                    var hr = +m.hour; if (hr === 24) hr = 0;
                    var mi = +m.minute, se = +m.second;
                    var asUtc = win.Date.UTC(y, mo - 1, da, hr, mi, se);
                    var baseSec = Math.floor(ms / 1000) * 1000;
                    var offsetMin = Math.round((baseSec - asUtc) / 60000);
                    var tzName = offsetMin === 240 ? 'Eastern Daylight Time' : 'Eastern Standard Time';
                    try {
                      var tp = nyTzNameFmt.formatToParts(d);
                      for (var j = 0; j < tp.length; j++) {
                        if (tp[j].type === 'timeZoneName' && tp[j].value) { tzName = tp[j].value; break; }
                      }
                    } catch (_) {}
                    return { y: y, mo: mo, da: da, hr: hr, mi: mi, se: se, offsetMin: offsetMin, tzName: tzName };
                  };

                  var WrappedDTF = function DateTimeFormat(locales, options) {
                    var loc = (locales === undefined) ? GHOST_LOC : locales;
                    var opts = (options && typeof options === 'object') ? Object.assign({}, options) : {};
                    if (opts.timeZone === undefined) opts.timeZone = GHOST_TZ;
                    return new OrigDTF(loc, opts);
                  };
                  WrappedDTF.prototype = OrigDTF.prototype;
                  if (OrigDTF.supportedLocalesOf) WrappedDTF.supportedLocalesOf = OrigDTF.supportedLocalesOf.bind(OrigDTF);
                  try { Object.setPrototypeOf(WrappedDTF, OrigDTF); } catch (_) {}
                  WrappedDTF.__moonTzWrapped = true;
                  try { Object.defineProperty(win.Intl, 'DateTimeFormat', { configurable: true, writable: true, value: WrappedDTF }); } catch (_) {}

                  ['NumberFormat', 'Collator', 'PluralRules', 'RelativeTimeFormat', 'ListFormat', 'DisplayNames'].forEach(function(name) {
                    try {
                      var Orig = win.Intl[name];
                      if (!Orig || Orig.__moonLocWrapped) return;
                      var W = function(locales, options) {
                        var loc = (locales === undefined) ? GHOST_LOC : locales;
                        return options === undefined ? new Orig(loc) : new Orig(loc, options);
                      };
                      W.prototype = Orig.prototype;
                      if (Orig.supportedLocalesOf) W.supportedLocalesOf = Orig.supportedLocalesOf.bind(Orig);
                      try { Object.setPrototypeOf(W, Orig); } catch (_) {}
                      W.__moonLocWrapped = true;
                      Object.defineProperty(win.Intl, name, { configurable: true, writable: true, value: W });
                    } catch (_) {}
                  });

                  if (needTzPatch && win.Date && win.Date.prototype && !win.Date.prototype.__moonTzPatched) {
                    var DPt = win.Date.prototype;
                    DPt.__moonTzPatched = true;
                    var DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
                    var MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
                    var pad2 = function(n) { return n < 10 ? '0' + n : '' + n; };
                    var pad4 = function(n) {
                      var s = '' + Math.abs(n);
                      while (s.length < 4) s = '0' + s;
                      return n < 0 ? '-' + s : s;
                    };
                    var oGetTime = DPt.getTime;
                    var oToLoc = DPt.toLocaleString;
                    var oToLocDate = DPt.toLocaleDateString;
                    var oToLocTime = DPt.toLocaleTimeString;

                    DPt.getTimezoneOffset = function() {
                      var ms = oGetTime.call(this);
                      if (isNaN(ms)) return NaN;
                      return getNyParts(ms).offsetMin;
                    };
                    DPt.toDateString = function() {
                      var ms = oGetTime.call(this);
                      if (isNaN(ms)) return 'Invalid Date';
                      var p = getNyParts(ms);
                      var dow = new win.Date(win.Date.UTC(p.y, p.mo - 1, p.da)).getUTCDay();
                      return DAYS[dow] + ' ' + MONTHS[p.mo - 1] + ' ' + pad2(p.da) + ' ' + pad4(p.y);
                    };
                    DPt.toTimeString = function() {
                      var ms = oGetTime.call(this);
                      if (isNaN(ms)) return 'Invalid Date';
                      var p = getNyParts(ms);
                      var sign = p.offsetMin <= 0 ? '+' : '-';
                      var abs = Math.abs(p.offsetMin);
                      var gmt = 'GMT' + sign + pad2(Math.floor(abs / 60)) + pad2(abs % 60);
                      return pad2(p.hr) + ':' + pad2(p.mi) + ':' + pad2(p.se) + ' ' + gmt + ' (' + p.tzName + ')';
                    };
                    DPt.toString = function() {
                      var ms = oGetTime.call(this);
                      if (isNaN(ms)) return 'Invalid Date';
                      return this.toDateString() + ' ' + this.toTimeString();
                    };
                    var wrapLoc = function(origFn) {
                      return function(locales, options) {
                        var loc = (locales === undefined) ? GHOST_LOC : locales;
                        var opts = (options && typeof options === 'object') ? Object.assign({}, options) : {};
                        if (opts.timeZone === undefined) opts.timeZone = GHOST_TZ;
                        return origFn.call(this, loc, opts);
                      };
                    };
                    if (oToLoc) DPt.toLocaleString = wrapLoc(oToLoc);
                    if (oToLocDate) DPt.toLocaleDateString = wrapLoc(oToLocDate);
                    if (oToLocTime) DPt.toLocaleTimeString = wrapLoc(oToLocTime);
                    DPt.getFullYear = function() { var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).y; };
                    DPt.getYear = function() { var ms = oGetTime.call(this); return isNaN(ms) ? NaN : (getNyParts(ms).y - 1900); };
                    DPt.getMonth = function() { var ms = oGetTime.call(this); return isNaN(ms) ? NaN : (getNyParts(ms).mo - 1); };
                    DPt.getDate = function() { var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).da; };
                    DPt.getDay = function() { var ms = oGetTime.call(this); if (isNaN(ms)) return NaN; var p = getNyParts(ms); return new win.Date(win.Date.UTC(p.y, p.mo - 1, p.da)).getUTCDay(); };
                    DPt.getHours = function() { var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).hr; };
                    DPt.getMinutes = function() { var ms = oGetTime.call(this); return isNaN(ms) ? NaN : getNyParts(ms).mi; };
                  }
                }
              } catch (_) {}
            }

            // 5. Synchronous iframe prototype propagation
            try {
              var IFP = win.HTMLIFrameElement && win.HTMLIFrameElement.prototype;
              if (IFP && !IFP.__moonIfPatched) {
                IFP.__moonIfPatched = true;
                var cwD = Object.getOwnPropertyDescriptor(IFP, 'contentWindow');
                if (cwD && cwD.get) {
                  Object.defineProperty(IFP, 'contentWindow', {
                    configurable: true,
                    get: function() {
                      var cw = cwD.get.call(this);
                      try { if (cw) protectWindow(cw); } catch (_) {}
                      return cw;
                    }
                  });
                }
              }
            } catch (_) {}
          }

          protectWindow(window);
          if (window !== window.top) return;

          var topHost = (location.hostname || '').toLowerCase();
          if (hostInList(topHost, DISABLED_HOSTS)) return;
          ${com.moonbrowser.android.adblock.PopupGuard.POPUP_GUARD_SCRIPT}

          // Strip ping= hyperlink auditing on clicks
          document.addEventListener('click', function(e) {
            var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
            if (a && a.hasAttribute('ping')) a.removeAttribute('ping');
          }, true);

          // AMP canonical auto-redirect
          if (AMP_ON) {
            function checkAmp() {
              try {
                var html = document.documentElement;
                if (html && (html.hasAttribute('amp') || html.hasAttribute('\u26A1'))) {
                  var link = document.querySelector('link[rel="canonical"]');
                  if (link && link.href && /^https:\/\//i.test(link.href) && link.href !== location.href) {
                    if (!sessionStorage.getItem('__moonAmp:' + link.href)) {
                      sessionStorage.setItem('__moonAmp:' + link.href, '1');
                      location.replace(link.href);
                    }
                  }
                }
              } catch (_) {}
            }
            if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', checkAmp, { once: true });
            else checkAmp();
          }

          // Cookie banner auto-reject / hide (2-shot, ZERO MutationObserver)
          if (COOKIE_ON) {
            var REJECT = '#onetrust-reject-all-handler,#CybotCookiebotDialogBodyButtonDecline,#didomi-notice-disagree-button,.cky-btn-reject,.osano-cm-deny,[aria-label="Reject all" i],[aria-label="Decline all" i]';
            var BANNERS = '#onetrust-banner-sdk,#CybotCookiebotDialog,#didomi-host,#qc-cmp2-container,.osano-cm-window,#cookie-banner,#cookie-consent,.cookie-banner,.cc-window';
            var handled = false;
            function checkCookies() {
              if (handled) return;
              try {
                var b = document.querySelector(REJECT);
                if (b && b.offsetParent !== null) {
                  try { b.click(); } catch (_) {}
                  handled = true;
                  try { if (window.MoonVaultBridge) window.MoonVaultBridge.onCookieBannerBlocked(); } catch (_) {}
                  return;
                }
                var el = document.querySelector(BANNERS);
                if (el) {
                  el.style.setProperty('display', 'none', 'important');
                  handled = true;
                  try { if (window.MoonVaultBridge) window.MoonVaultBridge.onCookieBannerBlocked(); } catch (_) {}
                }
              } catch (_) {}
            }
            function schedCookies() { checkCookies(); if (!handled) setTimeout(checkCookies, 1500); }
            if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', schedCookies, { once: true });
            else schedCookies();
          }
        })();
    """.trimIndent()
    }

    fun buildForceDarkJs(enable: Boolean): String = SmartForceDark.buildJs(enable)

    fun buildMuteMediaJs(muted: Boolean): String = """
        (function() {
          window.__moonMuted = $muted;
          function applyMute() {
            document.querySelectorAll('video, audio').forEach(function(m) { m.muted = window.__moonMuted; });
          }
          applyMute();
          if (window.__moonMuted && !window.__moonMuteMo) {
            window.__moonMuteMo = new MutationObserver(applyMute);
            window.__moonMuteMo.observe(document.documentElement || document, { childList: true, subtree: true });
          } else if (!window.__moonMuted && window.__moonMuteMo) {
            window.__moonMuteMo.disconnect();
            window.__moonMuteMo = null;
          }
        })();
    """.trimIndent()

    val READER_MODE_TOGGLE_JS = """
        (function() {
          var ex = document.getElementById('moon-reader-overlay');
          if (ex) { ex.remove(); document.documentElement.style.overflow = ''; return; }
          var root = document.querySelector('article') || document.querySelector('main') || document.body;
          if (!root) return;
          var title = (document.querySelector('h1') && document.querySelector('h1').innerText) || document.title || location.hostname;
          var paras = Array.prototype.slice.call(root.querySelectorAll('h1,h2,h3,p,blockquote,pre,ul,ol'))
            .filter(function(el) { return !el.closest('nav,header,footer,aside') && (el.innerText || '').trim().length > 20; });
          var ov = document.createElement('div');
          ov.id = 'moon-reader-overlay';
          ov.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:#0d0f17;color:#e6ebff;overflow-y:auto;padding:56px 18px 80px;font-family:Georgia,serif;line-height:1.75;font-size:18px;';
          var close = document.createElement('button');
          close.textContent = '✕ Exit Reader';
          close.style.cssText = 'position:fixed;top:12px;right:14px;background:#222a45;color:#fff;border:1px solid #7c8cff;border-radius:8px;padding:6px 12px;font:600 13px sans-serif;';
          close.onclick = function() { ov.remove(); document.documentElement.style.overflow = ''; };
          var wrap = document.createElement('div');
          wrap.style.cssText = 'max-width:680px;margin:0 auto;';
          var h1 = document.createElement('h1');
          h1.textContent = title;
          h1.style.cssText = 'font-size:24px;line-height:1.3;margin-bottom:14px;color:#fff;';
          wrap.appendChild(h1);
          if (!paras.length) {
            var p = document.createElement('p');
            p.textContent = (document.body.innerText || '').slice(0, 10000);
            wrap.appendChild(p);
          } else {
            paras.forEach(function(el) {
              var c = document.createElement(el.tagName);
              c.textContent = el.innerText.trim();
              c.style.marginBottom = '14px';
              wrap.appendChild(c);
            });
          }
          ov.appendChild(close);
          ov.appendChild(wrap);
          document.documentElement.style.overflow = 'hidden';
          document.body.appendChild(ov);
        })();
    """.trimIndent()

    val HOVER_CONVERTER_SCRIPT = """
        (function() {
          if (window.__moonConvInit) return;
          window.__moonConvInit = true;
          var RATES = { USD: 1, EUR: 0.92, GBP: 0.79, JPY: 152, TRY: 35.5 };
          var tip = null;
          function show(msg) {
            if (!tip) {
              tip = document.createElement('div');
              tip.style.cssText = 'position:fixed;bottom:16px;left:50%;transform:translateX(-50%);z-index:2147483647;background:#151a2c;color:#e6ebff;border:1px solid #7c8cff;border-radius:10px;padding:7px 14px;font:600 13px sans-serif;box-shadow:0 6px 18px rgba(0,0,0,0.5);';
              (document.body || document.documentElement).appendChild(tip);
            }
            tip.textContent = msg;
            tip.style.display = 'block';
            clearTimeout(tip._t);
            tip._t = setTimeout(function() { if (tip) tip.style.display = 'none'; }, 3500);
          }
          document.addEventListener('selectionchange', function() {
            var s = (window.getSelection ? window.getSelection().toString() : '').trim();
            if (!s || s.length > 36) return;
            var cm = s.match(/^(\$|€|£|¥|₺)\s*([\d,]+(?:\.\d+)?)$/);
            if (cm) {
              var map = { '$': 'USD', '€': 'EUR', '£': 'GBP', '¥': 'JPY', '₺': 'TRY' };
              var code = map[cm[1]];
              var n = parseFloat(cm[2].replace(/,/g, ''));
              if (code && isFinite(n)) {
                var usd = n / RATES[code];
                var parts = ['USD','EUR','GBP','TRY'].filter(function(k){ return k !== code; }).map(function(k){ return (usd * RATES[k]).toFixed(2) + ' ' + k; });
                show(parts.slice(0, 3).join(' · '));
              }
              return;
            }
            var um = s.match(/^(-?[\d.]+)\s*(°?f|°?c|km|mi|lbs?|kg|ft|cm)$/i);
            if (um) {
              var v = parseFloat(um[1]), u = um[2].toLowerCase().replace('°', '');
              if (u === 'f') show(((v - 32) * 5 / 9).toFixed(1) + ' °C');
              else if (u === 'c') show((v * 9 / 5 + 32).toFixed(1) + ' °F');
              else if (u === 'km') show((v * 0.621371).toFixed(2) + ' mi');
              else if (u === 'mi') show((v * 1.60934).toFixed(2) + ' km');
              else if (u === 'lb' || u === 'lbs') show((v * 0.453592).toFixed(2) + ' kg');
              else if (u === 'kg') show((v * 2.20462).toFixed(2) + ' lbs');
              else if (u === 'ft') show((v * 30.48).toFixed(1) + ' cm');
              else if (u === 'cm') show((v / 30.48).toFixed(2) + ' ft');
            }
          });
        })();
    """.trimIndent()

    val PASSWORD_BRIDGE_SCRIPT = """
        (function() {
          if (window.__moonPwdInit) return;
          window.__moonPwdInit = true;

          function findUsernameInput(root, pwInput) {
            var scope = pwInput.form || root || document;
            var candidates = Array.prototype.slice.call(scope.querySelectorAll(
              'input[type="email"], input[type="text"], input[type="tel"], input:not([type])'
            )).filter(function(el) {
              if (el.disabled || el.readOnly || el.type === 'hidden') return false;
              var r = el.getBoundingClientRect();
              return r.width > 0 && r.height > 0;
            });
            if (!candidates.length) return null;
            candidates.sort(function(a, b) {
              function score(el) {
                var s = 0;
                var ac = (el.autocomplete || '').toLowerCase();
                var nm = ((el.name || '') + ' ' + (el.id || '') + ' ' + (el.placeholder || '')).toLowerCase();
                if (ac.indexOf('username') >= 0 || ac.indexOf('email') >= 0) s += 10;
                if (el.type === 'email') s += 6;
                if (/user|email|login|account|id/.test(nm)) s += 5;
                if (el.value && el.value.trim().length > 0) s += 2;
                return s;
              }
              return score(b) - score(a);
            });
            return candidates[0];
          }

          var lastKey = '';
          function report(pw) {
            if (!pw || !pw.value || !window.MoonVaultBridge) return;
            var uEl = findUsernameInput(document, pw);
            var user = uEl ? uEl.value.trim() : '';
            var pass = pw.value;
            var origin = location.origin;
            if (!origin || origin === 'null') return;
            var k = origin + '|' + user + '|' + pass.length;
            if (k === lastKey) return;
            lastKey = k;
            try { window.MoonVaultBridge.onLoginSubmit(origin, user, pass); } catch (e) {}
          }

          document.addEventListener('submit', function(e) {
            var form = e.target;
            if (!form || !form.querySelector) return;
            var pw = form.querySelector('input[type="password"]');
            if (pw && pw.value) report(pw);
          }, true);

          document.addEventListener('click', function(e) {
            var btn = e.target && e.target.closest ? e.target.closest('button, input[type="submit"], [role="button"]') : null;
            if (!btn) return;
            var scope = btn.form || document;
            var pw = scope.querySelector('input[type="password"]');
            if (pw && pw.value) report(pw);
          }, true);

          function setNativeValue(el, val) {
            var desc = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
            if (desc && desc.set) desc.set.call(el, val);
            else el.value = val;
            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));
          }

          window.__moonAutofill = function(u, p) {
            var pws = Array.prototype.slice.call(document.querySelectorAll('input[type="password"]'))
              .filter(function(el) { return !el.disabled && !el.readOnly; });
            if (!pws.length) return false;
            var pw = pws[0];
            var uEl = findUsernameInput(document, pw);
            if (uEl && u) setNativeValue(uEl, u);
            if (p) setNativeValue(pw, p);
            return true;
          };

          var requested = '';
          function checkReady() {
            if (!window.MoonVaultBridge) return;
            var pw = document.querySelector('input[type="password"]');
            if (!pw) return;
            var origin = location.origin;
            if (!origin || origin === 'null' || requested === origin) return;
            requested = origin;
            try { window.MoonVaultBridge.onAutofillReady(origin); } catch (e) {}
          }

          // Security: never request saved credentials on page load. Only a real (trusted) user
          // interaction with a login field asks for autofill; the native side also requires a
          // recent real touch/key input before releasing any password.
          function onLoginFieldGesture(e) {
            if (!e || e.isTrusted !== true) return;
            var t = e.target;
            if (!t || t.tagName !== 'INPUT') return;
            var ty = (t.type || 'text').toLowerCase();
            if (ty === 'password' || ty === 'email' || ty === 'text' || ty === 'tel' || ty === 'username') {
              requested = '';
              checkReady();
            }
          }
          document.addEventListener('focusin', onLoginFieldGesture, true);
          document.addEventListener('touchstart', onLoginFieldGesture, true);
          document.addEventListener('pointerdown', onLoginFieldGesture, true);
          document.addEventListener('keydown', onLoginFieldGesture, true);
        })();
    """.trimIndent()

    val YOUTUBE_ADBLOCK_SCRIPT = """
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
              if ('mealbarPromoRenderer' in obj) delete obj.mealbarPromoRenderer;
              if ('upsellDialogRenderer' in obj) delete obj.upsellDialogRenderer;
              if (obj.auxiliaryUi && obj.auxiliaryUi.messageRenderers) {
                delete obj.auxiliaryUi.messageRenderers.upsellDialogRenderer;
                delete obj.auxiliaryUi.messageRenderers.mealbarPromoRenderer;
              }
              if (obj.playerResponse && typeof obj.playerResponse === 'object') stripAds(obj.playerResponse);
            } catch (e) {}
            return obj;
          }

          var origParse = JSON.parse;
          JSON.parse = function() {
            return stripAds(origParse.apply(this, arguments));
          };
          if (window.Response && Response.prototype.json) {
            var origJson = Response.prototype.json;
            Response.prototype.json = function() {
              return origJson.apply(this, arguments).then(stripAds);
            };
          }

          var ytCss = 'ytm-promoted-sparkles-web-renderer, ytm-promoted-video-renderer, ytd-ad-slot-renderer, ad-slot-renderer, ytm-companion-ad-renderer, ytd-mealbar-promo-renderer, ytm-mealbar-promo-renderer, yt-mealbar-promo-renderer, ytd-banner-promo-renderer, #player-ads, #masthead-ad, .ad-showing .ytp-ad-module, .ytp-ad-overlay-container { display: none !important; }';
          function injectCss() {
            if (document.getElementById('moon-yt-css')) return;
            var s = document.createElement('style');
            s.id = 'moon-yt-css';
            s.textContent = ytCss;
            (document.head || document.documentElement).appendChild(s);
          }

          var adRetryTimer = null;
          var observedPlayer = null;
          var playerObserver = null;

          function checkAndSkip() {
            injectCss();
            var player = document.querySelector('.html5-video-player');
            if (!player) return;
            if (player !== observedPlayer) {
              observedPlayer = player;
              if (playerObserver) playerObserver.disconnect();
              playerObserver = new MutationObserver(checkAndSkip);
              playerObserver.observe(player, { attributes: true, attributeFilter: ['class'] });
            }
            if (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting')) {
              var v = player.querySelector('video');
              if (v) {
                v.muted = true;
                if (isFinite(v.duration) && v.duration > 0) v.currentTime = v.duration;
                v.playbackRate = 16;
              }
              var btns = document.querySelectorAll('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern');
              btns.forEach(function(b) { try { b.click(); } catch (e) {} });
              if (!adRetryTimer) {
                adRetryTimer = setTimeout(function() {
                  adRetryTimer = null;
                  checkAndSkip();
                }, 250);
              }
            }
          }

          function attachHooks() {
            checkAndSkip();
            var root = document.documentElement || document;
            new MutationObserver(function() {
              if (document.querySelector('.html5-video-player') !== observedPlayer) checkAndSkip();
            }).observe(root, { childList: true, subtree: true });
          }

          if (document.readyState === 'loading') {
            document.addEventListener('DOMContentLoaded', attachHooks);
          } else {
            attachHooks();
          }
        })();
    """.trimIndent()

    val GOOGLE_PROMO_BLOCK_SCRIPT = """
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
            new MutationObserver(function(mutations) {
              for (var i = 0; i < mutations.length; i++) {
                var added = mutations[i].addedNodes;
                for (var j = 0; j < added.length; j++) {
                  if (added[j].nodeType === 1) checkElement(added[j]);
                }
              }
            }).observe(root, { childList: true, subtree: true });
          }

          if (document.readyState === 'loading') {
            document.addEventListener('DOMContentLoaded', startObserver);
          } else {
            startObserver();
          }
        })();
    """.trimIndent()

    fun buildCosmeticInjectJs(selectors: List<String>): String {
        if (selectors.isEmpty()) return ""
        val clean = selectors.map { it.trim() }.filter {
            it.isNotEmpty() &&
                !it.contains("</style") &&
                !it.contains(":style(") &&
                !it.contains(":has-text(") &&
                !it.contains(":-abp-") &&
                !it.contains(":upward(") &&
                !it.contains(":xpath(") &&
                !it.contains(":matches-css(")
        }
        if (clean.isEmpty()) return ""
        val css = clean.chunked(80).joinToString("\n") { chunk ->
            chunk.joinToString(", ") + " { display: none !important; }"
        }
        val quoted = JSONObject.quote(css)
        return """
            (function() {
              var css = $quoted;
              var el = document.getElementById('moon-cosmetic-style');
              if (!el) {
                el = document.createElement('style');
                el.id = 'moon-cosmetic-style';
                (document.head || document.documentElement).appendChild(el);
              }
              el.textContent = css;
            })();
        """.trimIndent()
    }

    fun buildAutofillJs(username: String, password: String): String {
        val u = JSONObject.quote(username)
        val p = JSONObject.quote(password)
        return "if (window.__moonAutofill) window.__moonAutofill($u, $p);"
    }
}

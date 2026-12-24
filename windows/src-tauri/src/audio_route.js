// Plays this page's sound on the output device the user picked, without telling the page about it.
//
// The engine only lets a page use another device while the "speaker selection" permission is on,
// and that permission also shows device names to the page. So this runs before any page script, in
// every frame, and:
//   * keeps the names out of enumerateDevices(), sinkId and setSinkId() unless the site was given
//     the microphone by the user (the engine shows names to those sites anyway);
//   * moves the page's media elements and AudioContexts to the picked device.
// Page scripts can replace built-in functions, so everything that touches a device name uses
// copies taken here, before the page runs.
(function install(win, TOKEN, BOOT_DEVICE) {
  'use strict';
  var NAME = '__moonAudioRoute';
  if (win[NAME]) return;

  var apply = win.Reflect.apply, construct = win.Reflect.construct, define = win.Object.defineProperty;
  var describe = win.Object.getOwnPropertyDescriptor, create = win.Object.create, assign = win.Object.assign;
  var P = win.Promise, then = P.prototype.then, Err = win.DOMException, Ev = win.Event;
  var later = win.setTimeout, listen = win.EventTarget.prototype.addEventListener;
  var unlisten = win.EventTarget.prototype.removeEventListener, dispatch = win.EventTarget.prototype.dispatchEvent;
  var Ref = win.WeakRef, deref = Ref && Ref.prototype.deref;
  var Weak = win.WeakMap, mapGet = Weak.prototype.get, mapSet = Weak.prototype.set;
  var mapHas = Weak.prototype.has, mapDelete = Weak.prototype.delete;

  function hidden(value) { return { __proto__: null, value: value, enumerable: false, configurable: true, writable: true }; }
  function getter(proto, key) { var d = proto && describe(proto, key); return d && d.get; }
  function noop() {}
  // An own `constructor` keeps the engine from reading the one page scripts can replace.
  function settle(promise, ok, fail) {
    define(promise, 'constructor', { __proto__: null, value: undefined });
    apply(then, promise, [ok, fail || noop]);
  }
  function expose(entry) {
    define(win, NAME, { __proto__: null, value: entry, enumerable: false, configurable: false, writable: false });
  }

  var MD = win.MediaDevices && win.MediaDevices.prototype;
  var Info = win.MediaDeviceInfo && win.MediaDeviceInfo.prototype;
  var Media = win.HTMLMediaElement && win.HTMLMediaElement.prototype;
  var enumerate = MD && MD.enumerateDevices;
  var devices = null;
  try { devices = win.navigator.mediaDevices; } catch (_) {}
  if (!devices || !enumerate || !Info || !Media || !Media.setSinkId || !Ref) {
    // The engine has no device selection here (plain http pages, for example).
    expose(function (token, action) { return token === TOKEN && action ? 'unsupported' : undefined; });
    return;
  }
  var kindOf = getter(Info, 'kind'), idOf = getter(Info, 'deviceId'), labelOf = getter(Info, 'label');

  // ---- What the page may see ----

  function blankOutput() {
    var o = create(Info);
    function fields() { return { deviceId: '', kind: 'audiooutput', label: '', groupId: '' }; }
    define(o, 'deviceId', hidden(''));
    define(o, 'kind', hidden('audiooutput'));
    define(o, 'label', hidden(''));
    define(o, 'groupId', hidden(''));
    define(o, 'toJSON', hidden(fields));
    return o;
  }
  function micAllowed(list) {
    for (var i = 0; i < list.length; i++) {
      if (apply(kindOf, list[i], []) === 'audioinput' && apply(idOf, list[i], []) !== '') return true;
    }
    return false;
  }
  // Exactly what the engine shows without any permission: one unnamed output, if there is any.
  function pageView(list) {
    if (micAllowed(list)) return list;
    var out = new win.Array(), seen = false;
    for (var i = 0; i < list.length; i++) {
      if (apply(kindOf, list[i], []) !== 'audiooutput') { out[out.length] = list[i]; continue; }
      if (apply(idOf, list[i], []) === '') return list;
      if (!seen) { seen = true; out[out.length] = blankOutput(); }
    }
    return out;
  }
  define(MD, 'enumerateDevices', { __proto__: null, enumerable: true, configurable: true, writable: true, value: {
    enumerateDevices() {
      var native = apply(enumerate, this, []);
      return new P(function (ok, fail) { settle(native, function (list) { ok(pageView(list)); }, fail); });
    }
  }.enumerateDevices });

  // When the engine hands over the device list it first looks for `then` on that list, so a page
  // could wait there and read the names. Nothing may be placed there; own properties still work.
  var List = win.Array.prototype;
  // An earlier run that was cut short may have placed it already.
  try { define(List, 'then', { __proto__: null, enumerable: false, configurable: false,
    get: function () { return undefined; },
    set: function (value) {
      if (this !== List) define(this, 'then', { __proto__: null, value: value, enumerable: true, configurable: true, writable: true });
    }
  }); } catch (_) {}

  // A new pop-up is reachable by its opener before this script runs inside it, so the opener's copy
  // prepares it. Windows of other sites refuse access, and are none of the opener's business anyway.
  // Any other failure (a page can force one by using up the stack) must not hand out the window.
  var errorName = getter(Err.prototype, 'name');
  function prepare(opened) {
    if (!opened || opened === win) return opened;
    try {
      install(opened, TOKEN, target);
    } catch (e) {
      if (apply(errorName, e, []) !== 'SecurityError') throw e;
    }
    return opened;
  }
  var open = win.open, openDocument = win.Document.prototype.open;
  define(win, 'open', { __proto__: null, enumerable: true, configurable: true, writable: true, value: {
    open() { return prepare(apply(open, this, arguments)); }
  }.open });
  define(win.Document.prototype, 'open', { __proto__: null, enumerable: true, configurable: true, writable: true, value: {
    open() {
      var opened = apply(openDocument, this, arguments);
      return arguments.length > 2 ? prepare(opened) : opened;
    }
  }.open });
  var Pip = win.DocumentPictureInPicture && win.DocumentPictureInPicture.prototype;
  var requestWindow = Pip && Pip.requestWindow;
  if (requestWindow) {
    define(Pip, 'requestWindow', { __proto__: null, enumerable: true, configurable: true, writable: true, value: {
      requestWindow() {
        var native = apply(requestWindow, this, arguments);
        return new P(function (ok, fail) { settle(native, function (opened) {
          try { ok(prepare(opened)); } catch (e) { fail(e); }
        }, fail); });
      }
    }.requestWindow });
    // The page can also reach that window through these, before requestWindow() is done.
    var PipEvent = win.DocumentPictureInPictureEvent && win.DocumentPictureInPictureEvent.prototype;
    var prepared = function (proto) {
      var native = getter(proto, 'window');
      if (native) define(proto, 'window', { __proto__: null, enumerable: true, configurable: true, set: undefined, get: describe({
        get window() { return prepare(apply(native, this, [])); }
      }, 'window').get });
      return native;
    };
    var pipWindow = prepared(Pip);
    prepared(PipEvent);
    var pip = win.documentPictureInPicture;
    if (pip && pipWindow) apply(listen, pip, ['enter', function () { prepare(apply(pipWindow, pip, [])); }, true]);
  }

  // ---- Routing ----

  var target = '', sink = '', state = 'off', run = 0, choice = 0, watching = false;
  var refs = [], known = new Weak(), pageSink = new Weak(), pinned = new Weak(), chosen = new Weak();

  // The page's own choice of device: exactly the id it picked itself while it was allowed to see
  // devices. Any other id the engine reports was set by us, maybe through the copy of this script
  // in another frame, and the page must not learn it.
  function ownSink(player, real) {
    if (apply(mapHas, pageSink, [player])) return apply(mapGet, pageSink, [player]);
    if (typeof real !== 'string' || real === 'default') return real;
    return apply(mapGet, chosen, [player]) === real ? real : '';
  }

  // Two kinds of players: media elements and AudioContexts. Same methods, different errors.
  function hook(proto, denied) {
    var api = { set: proto.setSinkId, get: getter(proto, 'sinkId') };
    define(proto, 'sinkId', { __proto__: null, enumerable: true, configurable: true, set: undefined, get: describe({
      get sinkId() {
        return ownSink(this, apply(api.get, this, []));
      }
    }, 'sinkId').get });
    define(proto, 'setSinkId', { __proto__: null, enumerable: true, configurable: true, writable: true, value: {
      setSinkId(id) {
        var player = this;
        apply(api.get, player, []); // throws for foreign objects, like the original
        if (arguments.length === 0) return apply(api.set, player, []);
        if (api !== elements && typeof id === 'object' && id !== null) {
          // AudioContext({type: 'none'}): the page wants no sound at all, so there is nothing to route.
          return new P(function (ok, fail) {
            settle(apply(api.set, player, [id]), function () {
              apply(mapDelete, pageSink, [player]);
              apply(mapSet, pinned, [player, choice]);
              ok();
            }, fail);
          });
        }
        id = '' + id;
        if (id === '' || (id === 'default' && api === elements)) {
          apply(mapDelete, pinned, [player]);
          if (!apply(mapHas, pageSink, [player])) return apply(api.set, player, [id]);
          apply(mapSet, pageSink, [player, id]);
          route(player);
          return new P(function (ok) { ok(); });
        }
        // A real device id: only for sites that may see devices without our permission.
        return new P(function (ok, fail) {
          settle(apply(enumerate, devices, []), function (list) {
            if (!micAllowed(list)) { fail(denied(id)); return; }
            settle(apply(api.set, player, [id]), function () {
              apply(mapSet, chosen, [player, id]);
              apply(mapDelete, pageSink, [player]);
              apply(mapSet, pinned, [player, choice]);
              ok();
            }, fail);
          }, fail);
        });
      }
    }.setSinkId });
    return api;
  }
  var elements = hook(Media, function () {
    return new Err('No permission to use requested device', 'SecurityError');
  });
  var NativeContext = win.AudioContext, contexts = null;
  if (NativeContext && NativeContext.prototype.setSinkId) {
    contexts = hook(NativeContext.prototype, function (id) {
      return new Err('AudioContext.setSinkId(): failed: the device ' + id + ' is not found.', 'NotFoundError');
    });
  }

  function apiOf(player) {
    try { apply(elements.get, player, []); return elements; } catch (_) {}
    try { if (contexts) { apply(contexts.get, player, []); return contexts; } } catch (_) {}
    return null;
  }
  function track(player) {
    if (apply(mapHas, known, [player])) return;
    apply(mapSet, known, [player, true]);
    if (refs.length >= 64) {
      var live = [];
      for (var i = 0; i < refs.length; i++) if (apply(deref, refs[i], [])) live[live.length] = refs[i];
      refs = live;
    }
    refs[refs.length] = new Ref(player);
  }
  function route(player) {
    // The site's own device picker wins until the user picks in the browser again.
    if (!sink || apply(mapGet, pinned, [player]) === choice) return;
    var api = apiOf(player);
    if (!api) return;
    var now = apply(api.get, player, []);
    if (typeof now === 'object' && now !== null) return;
    apply(mapSet, pageSink, [player, ownSink(player, now)]);
    if (now !== sink) settle(apply(api.set, player, [sink]), noop, retry);
  }
  function unroute(player) {
    var api = apiOf(player);
    if (!api || !apply(mapHas, pageSink, [player])) return;
    var own = apply(mapGet, pageSink, [player]);
    apply(mapDelete, pageSink, [player]);
    settle(apply(api.set, player, [own]), noop, function () {
      settle(apply(api.set, player, ['']), noop);
    });
  }
  function each(fn) {
    for (var i = 0; i < refs.length; i++) {
      var player = apply(deref, refs[i], []);
      if (player) try { fn(player); } catch (_) {}
    }
  }

  // Windows cuts the names it lists to 31 characters, and the engine adds " (1234:abcd)" or
  // " (Bluetooth)" to some. Lower is better, 0 is no match.
  function rank(label) {
    if (label.length < target.length) return 0;
    for (var i = 0; i < target.length; i++) if (label[i] !== target[i]) return 0;
    var extra = label.length - target.length;
    if (extra === 0) return 1;
    if (extra === 12 && label[target.length] === ' ' && label[target.length + 1] === '(') return 2;
    return target.length >= 30 ? 3 : 0;
  }
  var retries = 0;
  function retry() {
    if (!target || retries >= 4) return;
    var mine = run;
    apply(later, win, [function () { if (mine === run && target) find(); }, 150 << retries++]);
  }
  function find() {
    var mine = ++run;
    settle(apply(enumerate, devices, []), function (list) {
      if (mine !== run) return;
      var best = 0, id = '', named = false;
      for (var i = 0; i < list.length; i++) {
        if (apply(kindOf, list[i], []) !== 'audiooutput') continue;
        var dev = apply(idOf, list[i], []);
        if (dev === '') continue;
        named = true;
        if (dev === 'default' || dev === 'communications') continue;
        var r = rank(apply(labelOf, list[i], []));
        if (r && (!best || r < best)) { best = r; id = dev; }
      }
      state = id ? 'ok' : named ? 'missing' : 'blocked';
      sink = id;
      each(id ? route : unroute);
      if (!named) retry();
    }, function () {
      if (mine === run) { state = 'blocked'; retry(); }
    });
  }
  function devicesChanged() { retries = 0; find(); }
  function choose(name) {
    choice++;
    run++;
    retries = 0;
    target = name;
    if (!target) {
      sink = '';
      state = 'off';
      each(unroute);
      if (watching) { watching = false; apply(unlisten, devices, ['devicechange', devicesChanged]); }
      return;
    }
    state = 'pending';
    // Unplugged: fall back to the default device. Plugged in again: go back to the picked one.
    if (!watching) { watching = true; apply(listen, devices, ['devicechange', devicesChanged]); }
    find();
  }

  // ---- Finding the players ----

  var play = Media.play;
  define(Media, 'play', { __proto__: null, enumerable: true, configurable: true, writable: true, value: {
    play() {
      try { if (apiOf(this)) { track(this); route(this); } } catch (_) {}
      return apply(play, this, arguments);
    }
  }.play });
  var eventTarget = getter(win.Event.prototype, 'target');
  function started(e) {
    try {
      var player = apply(eventTarget, e, []);
      if (apiOf(player) === elements) { retries = 0; track(player); route(player); }
    } catch (_) {}
  }
  // autoplay never calls play()
  apply(listen, win, ['loadstart', started, true]);
  apply(listen, win, ['play', started, true]);

  if (contexts) {
    var RoutedContext = new win.Proxy(NativeContext, {
      __proto__: null,
      construct: function (Native, args, newTarget) {
        var options = args[0], wanted = options && options.sinkId;
        if (typeof wanted === 'string' && wanted !== '') {
          args = [assign({}, options, { sinkId: '' })];
        } else {
          wanted = '';
        }
        var ctx = construct(Native, args, newTarget);
        try {
          track(ctx);
          route(ctx);
          if (wanted) settle(ctx.setSinkId(wanted), noop, function () { apply(dispatch, ctx, [new Ev('error')]); });
        } catch (_) {}
        return ctx;
      }
    });
    define(win, 'AudioContext', hidden(RoutedContext));
    define(NativeContext.prototype, 'constructor', hidden(RoutedContext));
  }

  expose(function (token, action, name) {
    if (token !== TOKEN) return undefined;
    if (action === 'set') choose(name);
    return state === 'blocked' && !refs.length ? 'blocked-quiet' : state;
  });
  if (BOOT_DEVICE) choose(BOOT_DEVICE);
})(window, "__MOON_TOKEN__", "__MOON_DEVICE__");

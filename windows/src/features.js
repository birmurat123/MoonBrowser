// MoonBrowser feature pack: multi-language UI, bookmarks bar & manager, New Tab customization,
// What's New / Gaming Hub / AI Hub pages, extensions, on-device translation, tab dragging.
// Loaded BEFORE app.js: app.js globals (invoke, snapshot, escapeHtml, ...) are used only inside functions.

let tabDragActive = false;
let ntpBgData = null;
let ntpBgLoaded = false;
let hubRenderedKey = '';
let gamingKind = 'free';
const gamingCache = {};
const aiState = { tools: null, models: null, chat: [], model: '', reqId: '', pulling: null, install: {}, loading: false };
const bmMgr = { folder: null, query: '', editing: null };
let bmBarKey = '';
let extInfo = null;
let extBusy = false;
let whatsNewChecked = false;
const onboardingUse = { gaming: false, ai: false, lite: false, installOllama: false, answeredByInstaller: false };
// app.js (which defines invoke) loads after this file, so wait until both deferred scripts have run
document.addEventListener('DOMContentLoaded', () => {
  invoke('was_install_mods_answered').then(v => { onboardingUse.answeredByInstaller = Boolean(v); }).catch(() => {});
});

// ---------------------------------------------------------------------------
// Interface languages (DOM translator; English is the inline source language).
// Other languages live in locales/<code>.js and are loaded only when selected,
// so English startup parses no extra dictionary data.
// ---------------------------------------------------------------------------

const UI_LANGS = [
  ['en', 'English'], ['tr', 'Türkçe (Turkish)'], ['es', 'Español (Spanish)'], ['ja', '日本語 (Japanese)'],
  ['zh', '简体中文 (Chinese)'], ['hi', 'हिन्दी (Hindi)'], ['de', 'Deutsch (German)'], ['fr', 'Français (French)'],
  ['pt', 'Português (Portuguese)'], ['ru', 'Русский (Russian)'], ['ko', '한국어 (Korean)'], ['it', 'Italiano (Italian)'],
];
const I18N_DICTS = {};
let i18nLoading = '';

function isUiLang(code) { return UI_LANGS.some(l => l[0] === code); }
function uiLangOf(s) { return s && isUiLang(s.ui_language) ? s.ui_language : 'en'; }
function uiLang() {
  const l = (typeof snapshot !== 'undefined' && snapshot && snapshot.settings && snapshot.settings.ui_language) || 'en';
  return isUiLang(l) ? l : 'en';
}
function i18nDict(lang) { return lang === 'en' ? null : (I18N_DICTS[lang] || null); }
function tr(en) {
  const d = i18nDict(uiLang());
  return d && Object.prototype.hasOwnProperty.call(d, en) ? d[en] : en;
}
// One-shot <script> load of locales/<lang>.js (same-origin, allowed by script-src 'self').
function i18nLoad(lang) {
  if (lang === 'en' || I18N_DICTS[lang] || i18nLoading === lang || !isUiLang(lang)) return;
  i18nLoading = lang;
  const s = document.createElement('script');
  s.src = `locales/${lang}.js`;
  const done = () => { s.remove(); if (i18nLoading === lang) i18nLoading = ''; if (!I18N_DICTS[lang]) I18N_DICTS[lang] = {}; applyI18n(); if (typeof updateFeaturesUi === 'function') updateFeaturesUi(); };
  s.onload = done;
  s.onerror = done; // missing file: empty dictionary, so everything stays English
  document.head.appendChild(s);
}

const i18nOrig = new WeakMap(); // node -> { raw, out } (text) or { [attr]: { raw, out } } (element)
const I18N_ATTRS = ['title', 'placeholder', 'aria-label'];
let i18nObserver = null;
let i18nAppliedLang = 'en';

function i18nNode(node, dict) {
  if (node.nodeType === Node.TEXT_NODE) {
    const cur = node.nodeValue;
    const prev = i18nOrig.get(node);
    const raw = prev && cur === prev.out ? prev.raw : cur;
    if (!raw || raw.length > 200) return;
    const key = raw.trim();
    if (dict && key && Object.prototype.hasOwnProperty.call(dict, key)) {
      const out = raw.replace(key, dict[key]);
      i18nOrig.set(node, { raw, out });
      if (cur !== out) node.nodeValue = out;
    } else if (prev) {
      i18nOrig.delete(node);
      if (cur !== raw) node.nodeValue = raw;
    }
    return;
  }
  if (node.nodeType !== Node.ELEMENT_NODE) return;
  const el = node;
  if (el.closest && el.closest('[data-no-i18n]')) return;
  let saved = i18nOrig.get(el);
  for (const attr of I18N_ATTRS) {
    if (!el.hasAttribute(attr)) continue;
    const cur = el.getAttribute(attr);
    const prev = saved && saved[attr];
    const raw = prev && cur === prev.out ? prev.raw : cur;
    if (dict && Object.prototype.hasOwnProperty.call(dict, raw)) {
      const out = dict[raw];
      if (!saved) { saved = {}; i18nOrig.set(el, saved); }
      saved[attr] = { raw, out };
      if (cur !== out) el.setAttribute(attr, out);
    } else if (prev) {
      delete saved[attr];
      if (cur !== raw) el.setAttribute(attr, raw);
    }
  }
}

function i18nWalk(root, dict) {
  if (!root) return;
  if (root.nodeType === Node.TEXT_NODE) { i18nNode(root, dict); return; }
  if (root.nodeType !== Node.ELEMENT_NODE) return;
  if (root.closest && root.closest('[data-no-i18n]')) return;
  i18nNode(root, dict);
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, {
    acceptNode(n) {
      if (n.nodeType === Node.ELEMENT_NODE) {
        if (n.hasAttribute('data-no-i18n')) return NodeFilter.FILTER_REJECT;
        const tag = n.tagName;
        if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'TEXTAREA') return NodeFilter.FILTER_REJECT;
      }
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  let n;
  while ((n = walker.nextNode())) i18nNode(n, dict);
}

function applyI18n() {
  const lang = uiLang();
  const dict = i18nDict(lang);
  if (lang !== 'en' && !dict) { i18nLoad(lang); return; } // re-applied when the file has loaded
  document.documentElement.lang = lang;
  if (lang === i18nAppliedLang && (lang === 'en' || i18nObserver)) return;
  i18nAppliedLang = lang;
  if (i18nObserver) { i18nObserver.disconnect(); i18nObserver = null; }
  i18nWalk(document.body, dict);
  if (dict) {
    i18nObserver = new MutationObserver((records) => {
      for (const r of records) {
        if (r.type === 'childList') r.addedNodes.forEach(nd => i18nWalk(nd, dict));
        else i18nNode(r.target, dict);
      }
    });
    i18nObserver.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: I18N_ATTRS });
  }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

function featIsWindows() { return !snapshot || !snapshot.platform || snapshot.platform === 'windows'; }
function shortText(s, n) { s = String(s || ''); return s.length > n ? s.slice(0, n - 1) + '…' : s; }
function isInternalUrl(u) { return typeof u === 'string' && /^moon:\/\/(newtab|whatsnew|gaming|ai|movies|settings|bookmarks)$/.test(u); }

// Privacy-first local favicon loader (direct-origin via Rust cache; off in Ghost)
const moonFaviconCache = new Map();
const moonFaviconPending = new Map();
const moonFaviconRetried = new Set();

function moonFavOriginKey(url) {
  try {
    const u = new URL(url);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return '';
    return u.hostname.toLowerCase() + (u.port ? ':' + u.port : '');
  } catch (_) { return ''; }
}

function moonGetCachedFavicon(url) {
  const key = moonFavOriginKey(url);
  if (!key) return null;
  const v = moonFaviconCache.get(key);
  return typeof v === 'string' ? v : null;
}

// Bookmark logo backfill: a small queue so many saved bookmarks never start a burst of requests.
const moonFavBackfillQueue = [];
const moonFavBackfillQueued = new Set();
let moonFavBackfillActive = 0;
const MOON_FAV_BACKFILL_LIMIT = 3;
let moonFavBackfillRefreshTimer = 0;

function moonFavGhostOff() {
  return typeof snapshot !== 'undefined' && snapshot && snapshot.is_ghost_window;
}

function moonScheduleBookmarkFaviconRefresh() {
  if (moonFavBackfillRefreshTimer) return;
  moonFavBackfillRefreshTimer = setTimeout(() => {
    moonFavBackfillRefreshTimer = 0;
    moonRefreshBookmarkFaviconViews();
  }, 120);
}

// Folder and overflow bookmark menus draw icons from the in-memory cache, so refresh an
// open bookmark menu once after new logos arrive.
function moonRefreshBookmarkFaviconViews() {
  if (typeof moonMenu === 'undefined' || !moonMenu || !moonMenu.anchor || !moonMenu.pops || !moonMenu.pops.length) return;
  if (typeof bmEntries === 'undefined' || typeof bmFolderMenuItems !== 'function') return;
  const anchor = moonMenu.anchor;
  if (!anchor.classList || !anchor.classList.contains('bm-chip')) return;
  const r = anchor.getBoundingClientRect();
  const more = anchor.classList.contains('bm-more');
  const entry = bmEntries.find(en => en.folder && en.folder.chip === anchor);
  if (more) moonOpenMenu(bmOverflowMenuItems(), r.right, r.bottom + 4, { anchor, alignRight: true });
  else if (entry) moonOpenMenu(bmFolderMenuItems(entry.folder), r.left, r.bottom + 4, { anchor });
}

function moonPumpFavBackfill() {
  while (moonFavBackfillActive < MOON_FAV_BACKFILL_LIMIT && moonFavBackfillQueue.length) {
    const url = moonFavBackfillQueue.shift();
    const key = moonFavOriginKey(url);
    moonFavBackfillQueued.delete(key);
    if (!key || moonFaviconCache.has(key)) continue;
    moonFavBackfillActive++;
    moonLoadFavicon(url, null, true).finally(() => {
      moonFavBackfillActive--;
      moonPumpFavBackfill();
    });
  }
}

// Queue favicons for saved bookmarks that are not cached yet (e.g. bookmarks inside folders).
function moonBackfillBookmarkFavicons(list) {
  if (!Array.isArray(list) || !list.length || moonFavGhostOff()) return;
  for (const b of list) {
    const url = b && b.url;
    const key = url ? moonFavOriginKey(url) : '';
    if (!key || moonFaviconCache.has(key) || moonFaviconPending.has(key) || moonFavBackfillQueued.has(key)) continue;
    moonFavBackfillQueued.add(key);
    moonFavBackfillQueue.push(url);
  }
  moonPumpFavBackfill();
}

// Visited bookmarked pages: fill in the logo if the bookmark does not have one yet.
function moonRefreshVisitedBookmarkFavicons(tabs) {
  if (!Array.isArray(tabs) || moonFavGhostOff()) return;
  const bms = (typeof snapshot !== 'undefined' && snapshot && snapshot.bookmarks) || [];
  if (!bms.length) return;
  const hosts = new Set();
  for (const t of tabs) {
    const k = t && t.url ? moonFavOriginKey(t.url) : '';
    if (k) hosts.add(k);
  }
  if (!hosts.size) return;
  moonBackfillBookmarkFavicons(bms.filter(b => {
    const k = moonFavOriginKey(b.url);
    return k && hosts.has(k) && !moonFaviconCache.get(k);
  }));
}

function moonApplyFaviconToEl(containerEl, dataUri) {
  if (!containerEl || !dataUri || !dataUri.startsWith('data:image/')) return;
  if (containerEl.querySelector('img.moon-fav-img')) return;
  const img = document.createElement('img');
  img.className = 'moon-fav-img';
  img.alt = '';
  img.decoding = 'async';
  img.src = dataUri;
  img.addEventListener('error', () => { img.remove(); containerEl.classList.remove('has-fav'); });
  containerEl.classList.add('has-fav');
  containerEl.appendChild(img);
}

function moonLoadFavicon(url, containerEl, allowRetry) {
  if (!url) return Promise.resolve(null);
  if (containerEl && containerEl.dataset) containerEl.dataset.favUrl = url;
  if (moonFavGhostOff()) return Promise.resolve(null);
  const key = moonFavOriginKey(url);
  if (!key) return Promise.resolve(null);
  if (moonFaviconCache.has(key)) {
    const cached = moonFaviconCache.get(key);
    // One retry per session for logos that were still missing (site offline earlier, etc.).
    if (!cached && allowRetry && !moonFaviconRetried.has(key)) {
      moonFaviconRetried.add(key);
      moonFaviconCache.delete(key);
    } else {
      if (cached && containerEl) moonApplyFaviconToEl(containerEl, cached);
      return Promise.resolve(cached || null);
    }
  }
  let p = moonFaviconPending.get(key);
  if (!p) {
    p = invoke('get_favicon', { url })
      .then((uri) => {
        const val = (typeof uri === 'string' && uri.startsWith('data:image/')) ? uri : null;
        moonFaviconCache.set(key, val);
        return val;
      })
      .catch(() => { moonFaviconCache.set(key, null); return null; })
      .finally(() => { moonFaviconPending.delete(key); });
    moonFaviconPending.set(key, p);
  }
  return p.then((uri) => {
    if (uri) {
      if (containerEl && containerEl.isConnected) moonApplyFaviconToEl(containerEl, uri);
      // Fill other visible slots for the same site (bookmark menus, panels, bar, tiles).
      document.querySelectorAll('.bm-letter[data-fav-url], .bmf-fav[data-fav-url], .sd-icon[data-fav-url]').forEach((el) => {
        if (el !== containerEl && moonFavOriginKey(el.dataset.favUrl) === key) moonApplyFaviconToEl(el, uri);
      });
      moonScheduleBookmarkFaviconRefresh();
    }
    return uri;
  });
}


function placeChromeToast(el) {
  if (!el) return;
  const chrome = document.getElementById('chrome-top');
  const bottom = chrome ? chrome.getBoundingClientRect().bottom : 72;
  const height = el.offsetHeight || 28;
  el.style.top = Math.max(6, Math.round(bottom - height - 6)) + 'px';
  el.style.left = '50%';
  el.style.right = 'auto';
  el.style.transform = 'translateX(-50%)';
}

function showActionToast(msg, actions, ms = 9000) {
  let el = document.getElementById('action-toast');
  if (!el) {
    el = document.createElement('div');
    el.id = 'action-toast';
    el.setAttribute('role', 'status');
    document.body.appendChild(el);
  }
  el.innerHTML = `<span class="at-msg"></span>`;
  el.querySelector('.at-msg').textContent = tr(msg);
  for (const a of actions || []) {
    const b = document.createElement('button');
    b.className = 'btn-secondary btn-sm';
    b.textContent = tr(a.label);
    b.addEventListener('click', () => { el.classList.add('hidden'); a.run(); });
    el.appendChild(b);
  }
  const x = document.createElement('button');
  x.className = 'btn-ghost btn-sm';
  x.textContent = '✕';
  x.setAttribute('aria-label', tr('Dismiss'));
  x.addEventListener('click', () => el.classList.add('hidden'));
  el.appendChild(x);
  el.classList.remove('hidden');
  placeChromeToast(el);
  clearTimeout(el._t);
  el._t = setTimeout(() => el.classList.add('hidden'), ms);
}

async function pickFile(filters, directory = false) {
  if (!dialog || !dialog.open) { showToast(tr('File dialogs are unavailable')); return null; }
  const r = await dialog.open({ multiple: false, directory, filters });
  if (!r) return null;
  return typeof r === 'string' ? r : (r.path || null);
}
async function pickSavePath(defaultPath, filters) {
  if (!dialog || !dialog.save) { showToast(tr('File dialogs are unavailable')); return null; }
  return await dialog.save({ defaultPath, filters });
}

// ---------------------------------------------------------------------------
// Bookmarks: folder tree, bar with native folder menus, manager panel
// ---------------------------------------------------------------------------

function bmTree(bookmarks) {
  const root = { name: '', path: '', folders: new Map(), items: [] };
  for (const b of bookmarks || []) {
    const parts = String(b.folder || '').split('/').map(x => x.trim()).filter(Boolean);
    let node = root;
    let path = '';
    for (const p of parts) {
      path = path ? `${path} / ${p}` : p;
      if (!node.folders.has(p)) node.folders.set(p, { name: p, path, folders: new Map(), items: [] });
      node = node.folders.get(p);
    }
    node.items.push(b);
  }
  return root;
}
function bmCount(node) {
  let n = node.items.length;
  for (const f of node.folders.values()) n += bmCount(f);
  return n;
}
function bmFolderPaths(node, out = []) {
  for (const f of node.folders.values()) { out.push(f.path); bmFolderPaths(f, out); }
  return out;
}
function bmFindFolder(root, path) {
  if (!path) return root;
  let node = root;
  for (const p of path.split('/').map(x => x.trim()).filter(Boolean)) {
    node = node.folders.get(p);
    if (!node) return null;
  }
  return node;
}
function bmAllInFolder(node, out = []) {
  out.push(...node.items);
  for (const f of node.folders.values()) bmAllInFolder(f, out);
  return out;
}
function bmMenuNodes(node) {
  const out = [];
  for (const f of node.folders.values()) {
    const kids = bmMenuNodes(f);
    out.push({ label: `📁 ${shortText(f.name, 48)}`, children: kids.length ? kids : [{ label: tr('No bookmarks here yet.'), action: '' }] });
  }
  if (node.folders.size && node.items.length) out.push({ separator: true });
  for (const b of node.items.slice(0, 500)) out.push({ label: shortText(b.title || b.url, 64), action: 'bm:' + b.id });
  const total = bmCount(node);
  if (total > 1 && node.path) {
    out.push({ separator: true });
    out.push({ label: `${tr('Open all')} (${Math.min(total, 20)})`, action: 'openall:' + node.path });
  }
  return out;
}

function bmOpen(b, how) {
  if (how === 'bg') invoke('open_tab_background', { url: b.url, incognito: false }).then(applySnapshot).then(() => showToast(tr('Opened in background')));
  else if (how === 'private') invoke('create_tab', { url: b.url, incognito: true }).then(applySnapshot);
  else if (how === 'new') invoke('create_tab', { url: b.url, incognito: false }).then(applySnapshot);
  else invoke('navigate', { input: b.url }).then(applySnapshot);
}

async function bmHandleMenuAction(act) {
  if (!act) return;
  if (act.startsWith('bm:')) {
    const b = snapshot.bookmarks.find(x => x.id === act.slice(3));
    if (b) bmOpen(b, 'here');
  } else if (act.startsWith('openall:')) {
    const node = bmFindFolder(bmTree(snapshot.bookmarks), act.slice(8));
    if (!node) return;
    for (const b of bmAllInFolder(node).slice(0, 20)) {
      await invoke('open_tab_background', { url: b.url, incognito: false }).catch(() => {});
    }
    refreshSnapshot();
  }
}

function renderBookmarksBarFeature(bmBar) {
  const bms = snapshot.bookmarks || [];
  const key = JSON.stringify([uiLang(), bms.map(b => [b.id, b.title, b.url, b.folder])]);
  if (key === bmBarKey && bmBar.childElementCount > 0) return;
  bmBarKey = key;
  bmBar.innerHTML = '';
  bmBar.setAttribute('data-no-i18n', '');
  const root = bmTree(bms);
  const strip = document.createElement('div');
  strip.className = 'bm-strip';
  bmBar.appendChild(strip);

  for (const f of root.folders.values()) {
    const chip = document.createElement('button');
    chip.className = 'bm-chip bm-folder';
    chip.innerHTML = `<span class="bm-ico">📁</span><span class="bm-label"></span><span class="bm-caret">▾</span>`;
    chip.querySelector('.bm-label').textContent = f.name;
    chip.title = `${f.name} (${bmCount(f)})`;
    chip.addEventListener('click', async () => {
      const r = chip.getBoundingClientRect();
      const act = await invoke('show_tree_menu', { x: r.left, y: r.bottom + 2, items: bmMenuNodes(f) });
      bmHandleMenuAction(act);
    });
    chip.addEventListener('contextmenu', async (e) => {
      e.preventDefault();
      const act = await invoke('show_tree_menu', {
        x: e.clientX, y: e.clientY, items: [
          { label: `${tr('Open all')} (${Math.min(bmCount(f), 20)})`, action: 'openall:' + f.path },
          { separator: true },
          { label: tr('Rename folder'), action: 'rename' },
          { label: tr('Delete folder'), action: 'delete' },
        ],
      });
      if (act === 'rename' || act === 'delete') { bmMgr.folder = f.path; if (openPanel !== 'bookmarks') togglePanel('bookmarks'); else renderPanel(); }
      else bmHandleMenuAction(act);
    });
    strip.appendChild(chip);
  }
  for (const b of root.items) {
    const chip = document.createElement('button');
    chip.className = 'bm-chip';
    let host = '';
    try { host = new URL(b.url).hostname.replace(/^www\./, ''); } catch (_) {}
    chip.innerHTML = `<span class="bm-letter"></span><span class="bm-label"></span>`;
    chip.querySelector('.bm-letter').textContent = (host || b.title || '?').charAt(0).toUpperCase();
    chip.querySelector('.bm-label').textContent = b.title || host || b.url;
    chip.title = `${b.title || ''}\n${b.url}`;
    chip.addEventListener('click', () => bmOpen(b, 'here'));
    chip.addEventListener('auxclick', (e) => { if (e.button === 1) { e.preventDefault(); bmOpen(b, 'bg'); } });
    chip.addEventListener('contextmenu', async (e) => {
      e.preventDefault();
      const act = await invoke('show_tree_menu', {
        x: e.clientX, y: e.clientY, items: [
          { label: tr('New Tab'), action: 'new' },
          { label: tr('Open link in background tab'), action: 'bg' },
          { label: tr('New Private Tab'), action: 'private' },
          { separator: true },
          { label: tr('Edit'), action: 'edit' },
          { label: tr('Delete'), action: 'delete' },
        ],
      });
      if (act === 'new' || act === 'bg' || act === 'private') bmOpen(b, act);
      else if (act === 'edit') { bmMgr.editing = b.id; bmMgr.folder = null; if (openPanel !== 'bookmarks') togglePanel('bookmarks'); else renderPanel(); }
      else if (act === 'delete') { snapshot.bookmarks = await invoke('delete_bookmark', { id: b.id }); bmBarKey = ''; renderChrome(); if (openPanel === 'bookmarks') renderPanel(); }
    });
    strip.appendChild(chip);
  }

  // Overflow » menu when the bar is wider than the window
  const more = document.createElement('button');
  more.className = 'bm-chip bm-more hidden';
  more.textContent = '»';
  more.title = tr('All bookmarks');
  more.addEventListener('click', async () => {
    const r = more.getBoundingClientRect();
    const act = await invoke('show_tree_menu', { x: r.left, y: r.bottom + 2, items: bmMenuNodes(root) });
    bmHandleMenuAction(act);
  });
  bmBar.appendChild(more);
  requestAnimationFrame(() => more.classList.toggle('hidden', strip.scrollWidth <= strip.clientWidth + 2));
}

async function renderBookmarkManager(titleEl, body) {
  titleEl.textContent = tr('Bookmarks');
  const bms = snapshot ? snapshot.bookmarks : [];
  const root = bmTree(bms);
  const folders = bmFolderPaths(root).sort((a, b) => a.localeCompare(b));
  if (bmMgr.folder && !folders.includes(bmMgr.folder)) bmMgr.folder = null;
  const q = bmMgr.query.trim().toLowerCase();
  let list;
  if (q) list = bms.filter(b => (b.title || '').toLowerCase().includes(q) || (b.url || '').toLowerCase().includes(q) || (b.folder || '').toLowerCase().includes(q));
  else if (bmMgr.folder === '') list = bms.filter(b => !b.folder);
  else if (bmMgr.folder) list = bms.filter(b => (b.folder || '') === bmMgr.folder);
  else list = bms.slice();
  const editing = bmMgr.editing ? bms.find(b => b.id === bmMgr.editing) : null;
  const act = activeTab();
  const canAddHere = act && /^https?:/.test(act.url || '');

  body.innerHTML = `
    <div class="bm-toolbar">
      <input id="bm-search" type="search" placeholder="${escapeHtml(tr('Search bookmarks...'))}" value="${escapeHtml(bmMgr.query)}" />
    </div>
    <div class="row" style="gap:6px;flex-wrap:wrap;">
      <button id="bm-import" class="btn-secondary btn-sm">${escapeHtml(tr('Import…'))}</button>
      <button id="bm-export-html" class="btn-secondary btn-sm">${escapeHtml(tr('Export HTML'))}</button>
      <button id="bm-export-json" class="btn-secondary btn-sm">${escapeHtml(tr('Export JSON'))}</button>
    </div>
    <button id="bm-open-full" class="btn-primary btn-sm" style="width:100%;margin-bottom:6px;">★ ${escapeHtml(tr('Open Full Bookmark Manager'))}</button>
    <div class="bm-folders" id="bm-folders" data-no-i18n>
      <button class="bm-folder-row ${bmMgr.folder === null ? 'active' : ''}" data-path="__all">📚 ${escapeHtml(tr('All bookmarks'))} <span class="muted">${bms.length}</span></button>
      <button class="bm-folder-row ${bmMgr.folder === '' ? 'active' : ''}" data-path="">📄 ${escapeHtml(tr('Unsorted'))} <span class="muted">${root.items.length}</span></button>
      ${folders.map(p => {
        const depth = p.split('/').length - 1;
        const node = bmFindFolder(root, p);
        return `<button class="bm-folder-row ${bmMgr.folder === p ? 'active' : ''}" data-path="${escapeHtml(p)}" style="padding-left:${8 + depth * 14}px;">📁 ${escapeHtml(p.split('/').pop().trim())} <span class="muted">${bmCount(node)}</span></button>`;
      }).join('')}
    </div>
    ${bmMgr.folder ? `
      <div class="card bm-folder-actions">
        <strong data-no-i18n>📁 ${escapeHtml(bmMgr.folder)}</strong>
        <div class="row" style="gap:6px;">
          <input id="bm-rename-input" type="text" value="${escapeHtml(bmMgr.folder)}" style="flex:1;" aria-label="${escapeHtml(tr('Rename folder'))}" />
          <button id="bm-rename" class="btn-secondary btn-sm">${escapeHtml(tr('Rename'))}</button>
        </div>
        <div class="row" style="gap:6px;">
          ${canAddHere ? `<button id="bm-add-here" class="btn-secondary btn-sm">${escapeHtml(tr('Add current page here'))}</button>` : ''}
          <button id="bm-open-all" class="btn-ghost btn-sm">${escapeHtml(tr('Open all'))}</button>
          <button id="bm-del-folder" class="btn-danger btn-sm">${escapeHtml(tr('Delete folder'))}</button>
        </div>
      </div>` : ''}
    ${editing ? `
      <div class="card bm-edit">
        <label class="field-label">${escapeHtml(tr('Title'))}</label>
        <input id="bm-ed-title" type="text" value="${escapeHtml(editing.title)}" />
        <label class="field-label">${escapeHtml(tr('Address'))}</label>
        <input id="bm-ed-url" type="text" value="${escapeHtml(editing.url)}" />
        <label class="field-label">${escapeHtml(tr('Folder'))}</label>
        <input id="bm-ed-folder" type="text" list="bm-folder-list" value="${escapeHtml(editing.folder || '')}" placeholder="${escapeHtml(tr('Unsorted'))}" />
        <datalist id="bm-folder-list">${folders.map(p => `<option value="${escapeHtml(p)}"></option>`).join('')}</datalist>
        <div class="row" style="gap:6px;">
          <button id="bm-ed-save" class="btn-primary btn-sm">${escapeHtml(tr('Save'))}</button>
          <button id="bm-ed-cancel" class="btn-ghost btn-sm">${escapeHtml(tr('Cancel'))}</button>
        </div>
      </div>` : ''}
    <div class="muted" style="font-size:11px;">${escapeHtml(tr('Drag ⋮⋮ to reorder or drop onto a folder.'))}</div>
    <div id="bm-list" class="bm-list" data-no-i18n>
      ${list.length === 0 ? `<p class="muted">${escapeHtml(tr(q ? 'No matching bookmarks.' : 'No bookmarks here yet.'))}</p>` : list.map(b => `
        <div class="bm-row" data-id="${escapeHtml(b.id)}" data-url="${escapeHtml(b.url)}">
          <span class="bm-handle" title="Drag">⋮⋮</span>
          <span class="bm-letter bm-row-fav" data-fav-url="${escapeHtml(b.url)}"><span class="fav-fallback">${escapeHtml(((b.title || b.url || '?').replace(/^https?:\/\/(www\.)?/i, '').charAt(0) || '?').toUpperCase())}</span></span>
          <div class="bm-row-main" data-act="open">
            <div class="list-item-title">${escapeHtml(b.title || b.url)}</div>
            <div class="list-item-sub">${escapeHtml(b.url)}${(q || bmMgr.folder === null) && b.folder ? ` · 📁 ${escapeHtml(b.folder)}` : ''}</div>
          </div>
          <button class="mini-btn" data-act="edit" title="${escapeHtml(tr('Edit'))}">✎</button>
          <button class="mini-btn" data-act="del" title="${escapeHtml(tr('Delete'))}">✕</button>
        </div>`).join('')}
    </div>
  `;

  const applyList = (next) => { snapshot.bookmarks = next; bmBarKey = ''; renderChrome(); renderPanel(); };
  const search = body.querySelector('#bm-search');
  search.addEventListener('input', () => {
    bmMgr.query = search.value;
    const pos = search.selectionStart;
    renderPanel().then(() => { const s2 = document.getElementById('bm-search'); if (s2) { s2.focus(); try { s2.setSelectionRange(pos, pos); } catch (_) {} } });
  });
  body.querySelectorAll('.bm-folder-row').forEach(btn => btn.addEventListener('click', () => {
    bmMgr.folder = btn.dataset.path === '__all' ? null : btn.dataset.path;
    bmMgr.query = '';
    renderPanel();
  }));
  body.querySelector('#bm-import').addEventListener('click', async () => {
    const path = await pickFile([{ name: 'Bookmarks', extensions: ['html', 'htm', 'json'] }]);
    if (!path) return;
    try {
      const r = await invoke('import_bookmarks_file', { path });
      const msg = r.speed_dial_added > 0
        ? tr('Imported {n} bookmarks ({s} added to Speed Dial)').replace('{n}', String(r.imported)).replace('{s}', String(r.speed_dial_added))
        : tr('Imported {n} bookmarks ({d} duplicates skipped)').replace('{n}', String(r.imported)).replace('{d}', String(r.skipped_duplicates));
      showToast(msg);
      await refreshSnapshot();
      bmBarKey = '';
    } catch (e) { showToast(String(e)); }
  });
  const doExport = async (format) => {
    const path = await pickSavePath(format === 'json' ? 'moonbrowser-bookmarks.json' : 'moonbrowser-bookmarks.html',
      [{ name: format.toUpperCase(), extensions: [format] }]);
    if (!path) return;
    try { const n = await invoke('export_bookmarks', { path, format }); showToast(`${tr('Bookmarks exported')} (${n})`); } catch (e) { showToast(String(e)); }
  };
  body.querySelector('#bm-export-html').addEventListener('click', () => doExport('html'));
  body.querySelector('#bm-export-json').addEventListener('click', () => doExport('json'));
  const openFullBtn = body.querySelector('#bm-open-full');
  if (openFullBtn) openFullBtn.addEventListener('click', () => { togglePanel('bookmarks'); openInternalPage('moon://bookmarks'); });
  body.querySelectorAll('.bm-row-fav[data-fav-url]').forEach(el => moonLoadFavicon(el.dataset.favUrl, el));

  if (bmMgr.folder) {
    body.querySelector('#bm-rename').addEventListener('click', async () => {
      const np = body.querySelector('#bm-rename-input').value.trim();
      if (!np || np === bmMgr.folder) return;
      const next = await invoke('rename_bookmark_folder', { oldPath: bmMgr.folder, newPath: np });
      bmMgr.folder = np.split('/').map(x => x.trim()).filter(Boolean).join(' / ');
      applyList(next);
    });
    const del = body.querySelector('#bm-del-folder');
    del.addEventListener('click', async () => {
      if (!del.dataset.armed) { del.dataset.armed = '1'; del.textContent = `${tr('Delete folder')}? (${bmCount(bmFindFolder(root, bmMgr.folder))})`; return; }
      const next = await invoke('delete_bookmark_folder', { path: bmMgr.folder });
      bmMgr.folder = null;
      applyList(next);
    });
    const addHere = body.querySelector('#bm-add-here');
    if (addHere) addHere.addEventListener('click', async () => {
      try { applyList(await invoke('add_bookmark_to_folder', { title: act.title || act.url, url: act.url, folder: bmMgr.folder })); } catch (e) { showToast(String(e)); }
    });
    body.querySelector('#bm-open-all').addEventListener('click', () => bmHandleMenuAction('openall:' + bmMgr.folder));
  }
  if (editing) {
    body.querySelector('#bm-ed-save').addEventListener('click', async () => {
      try {
        const next = await invoke('update_bookmark', {
          id: editing.id,
          title: body.querySelector('#bm-ed-title').value,
          url: body.querySelector('#bm-ed-url').value,
          folder: body.querySelector('#bm-ed-folder').value,
        });
        bmMgr.editing = null;
        applyList(next);
      } catch (e) { showToast(String(e)); }
    });
    body.querySelector('#bm-ed-cancel').addEventListener('click', () => { bmMgr.editing = null; renderPanel(); });
  }

  const listEl = body.querySelector('#bm-list');
  listEl.addEventListener('click', async (e) => {
    const row = e.target.closest('.bm-row');
    if (!row) return;
    const b = bms.find(x => x.id === row.dataset.id);
    if (!b) return;
    const a = e.target.closest('[data-act]');
    const what = a ? a.dataset.act : '';
    if (what === 'open') bmOpen(b, typeof moonOpenMode === 'function' ? moonOpenMode(e, typeof moonMiddleBackground === 'function' ? moonMiddleBackground() : true) : 'here');
    else if (what === 'edit') { bmMgr.editing = b.id; renderPanel(); }
    else if (what === 'del') applyList(await invoke('delete_bookmark', { id: b.id }));
  });
  listEl.addEventListener('auxclick', (e) => {
    const row = e.target.closest('.bm-row');
    if (e.button !== 1 || !row) return;
    const b = bms.find(x => x.id === row.dataset.id);
    if (b) { e.preventDefault(); bmOpen(b, moonOpenMode(e, typeof moonMiddleBackground === 'function' ? moonMiddleBackground() : true)); }
  });
  if (typeof moonBindLibraryKeys === 'function') moonBindLibraryKeys(listEl, '.bm-row');
  const bmSearchKeys = body.querySelector('#bm-search');
  if (bmSearchKeys) bmSearchKeys.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowDown') return;
    const first = listEl.querySelector('.bm-row');
    if (!first) return;
    e.preventDefault();
    first.focus();
    first.classList.add('selected');
  });

  // Pointer-driven drag (HTML5 drag & drop is taken by the native window): reorder or drop into a folder
  listEl.querySelectorAll('.bm-handle').forEach(h => h.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const row = h.closest('.bm-row');
    const id = row.dataset.id;
    row.classList.add('dragging');
    h.setPointerCapture(e.pointerId);
    let target = null;
    const clear = () => body.querySelectorAll('.drop-before,.drop-into').forEach(x => x.classList.remove('drop-before', 'drop-into'));
    const move = (ev) => {
      clear();
      const el = document.elementFromPoint(ev.clientX, ev.clientY);
      const r2 = el && el.closest('.bm-row');
      const f2 = el && el.closest('.bm-folder-row');
      if (r2 && r2.dataset.id !== id) { r2.classList.add('drop-before'); target = { row: r2.dataset.id }; }
      else if (f2 && f2.dataset.path !== '__all') { f2.classList.add('drop-into'); target = { folder: f2.dataset.path }; }
      else target = null;
    };
    const up = async () => {
      h.removeEventListener('pointermove', move);
      h.removeEventListener('pointerup', up);
      h.removeEventListener('pointercancel', up);
      row.classList.remove('dragging');
      clear();
      const b = bms.find(x => x.id === id);
      if (!target || !b) return;
      try {
        if (target.row) applyList(await invoke('move_bookmark', { id, beforeId: target.row }));
        else applyList(await invoke('update_bookmark', { id, title: b.title, url: b.url, folder: target.folder }));
      } catch (err) { showToast(String(err)); }
    };
    h.addEventListener('pointermove', move);
    h.addEventListener('pointerup', up);
    h.addEventListener('pointercancel', up);
  }));
}

// ---------------------------------------------------------------------------
// Settings additions
// ---------------------------------------------------------------------------

const EXTRA_THEMES = [
  { id: 'daylight', name: 'Daylight (Light)', accent: '#4f5bd5' },
  { id: 'oled_black', name: 'OLED Black', accent: '#8ea0ff' },
  { id: 'arcade_neon', name: 'Arcade Neon', accent: '#ff2d6f' },
  { id: 'forest_dusk', name: 'Forest Dusk', accent: '#3ddc84' },
];
function extraThemeChips(s) {
  return EXTRA_THEMES.map(t => `<button class="theme-chip ${s.theme_preset === t.id ? 'active' : ''}" data-preset="${t.id}" data-accent="${t.accent}"><span class="swatch-dot" style="background:${t.accent};"></span>${escapeHtml(t.name)}</button>`).join('');
}

function featureSettingsCards(s) {
  const win = featIsWindows();
  const mods = s.enabled_mods || [];
  const ghost = snapshot.is_ghost_window;
  return `
    <div class="card settings-card" data-keywords="language dil türkçe turkish english region español spanish 日本語 japanese 中文 chinese हिन्दी hindi deutsch german français french português portuguese русский russian 한국어 korean italiano italian">
      <span class="settings-section-tag">${escapeHtml(tr('Language'))}</span>
      <strong>${escapeHtml(tr('Language & Region'))}</strong>
      <label class="field-label">${escapeHtml(tr('Interface language'))}</label>
      <select id="set-ui-lang" data-no-i18n>
        ${UI_LANGS.map(([code, name]) => `<option value="${code}" ${uiLangOf(s) === code ? 'selected' : ''}>${escapeHtml(name)}</option>`).join('')}
      </select>
    </div>

    <div class="card settings-card" data-keywords="download folder location save ask tabs switch background new tab">
      <span class="settings-section-tag">${escapeHtml(tr('Downloads'))}</span>
      <strong>${escapeHtml(tr('Downloads & Tabs'))}</strong>
      <label class="field-label">${escapeHtml(tr('Download folder'))}</label>
      <div class="row" style="gap:6px;">
        <input id="set-dl-dir" type="text" readonly value="${escapeHtml(s.download_dir || '')}" placeholder="${escapeHtml(tr('System default'))}" style="flex:1;min-width:0;" />
        <button id="btn-dl-dir" class="btn-secondary btn-sm">${escapeHtml(tr('Choose…'))}</button>
        <button id="btn-dl-dir-reset" class="btn-ghost btn-sm" title="${escapeHtml(tr('Use default'))}">↺</button>
      </div>
      ${win ? `<label class="switch-row"><span>${escapeHtml(tr('Ask where to save each file'))}</span><input id="set-dl-ask" type="checkbox" ${s.ask_download_location ? 'checked' : ''} /></label>` : ''}
      <label class="switch-row"><span>${escapeHtml(tr('Switch to new tabs opened from links'))}</span><input id="set-switch-tabs" type="checkbox" ${s.switch_to_new_tabs !== false ? 'checked' : ''} /></label>
    </div>

    <div class="card settings-card" data-keywords="performance mode lite custom ram cpu battery memory optimize">
      <span class="settings-section-tag">${escapeHtml(tr('Performance Mode'))}</span>
      <strong>${escapeHtml(tr('Performance Mode'))}</strong>
      <div class="seg-row">
        <button class="seg-btn ${s.perf_mode === 'lite' ? 'active' : ''}" data-perf="lite">${escapeHtml(tr('Lite — lowest RAM & CPU'))}</button>
        <button class="seg-btn ${s.perf_mode !== 'lite' ? 'active' : ''}" data-perf="custom">${escapeHtml(tr('Custom — your own settings'))}</button>
      </div>
      <div class="muted" style="font-size:12px;">Lite sleeps background tabs after 3 minutes, caps tab RAM at 1.5 GB and turns off previews, sounds and the converter. Custom restores your own values.</div>
    </div>

    <div class="card settings-card" data-keywords="new tab page ntp background image wallpaper clock date greeting shortcuts speed dial customize">
      <span class="settings-section-tag">${escapeHtml(tr('New Tab Page'))}</span>
      <strong>${escapeHtml(tr('New Tab Page'))}</strong>
      <label class="switch-row"><span>${escapeHtml(tr('Clock'))}</span><input id="set-ntp-clock" type="checkbox" ${s.ntp_show_clock !== false ? 'checked' : ''} /></label>
      <label class="switch-row"><span>${escapeHtml(tr('Date'))}</span><input id="set-ntp-date" type="checkbox" ${s.ntp_show_date !== false ? 'checked' : ''} /></label>
      <label class="switch-row"><span>${escapeHtml(tr('Search box'))}</span><input id="set-ntp-search" type="checkbox" ${s.ntp_show_search !== false ? 'checked' : ''} /></label>
      <label class="switch-row"><span>${escapeHtml(tr('Shortcuts'))}</span><input id="set-ntp-sd" type="checkbox" ${s.ntp_show_speed_dial !== false ? 'checked' : ''} /></label>
      <label class="switch-row"><span>${escapeHtml(tr('Greeting'))}</span><input id="set-ntp-greet" type="checkbox" ${s.ntp_show_greeting ? 'checked' : ''} /></label>
      <input id="set-ntp-name" type="text" maxlength="40" placeholder="${escapeHtml(tr('Your name (optional)'))}" value="${escapeHtml(s.ntp_greeting_name || '')}" />
      <label class="field-label">${escapeHtml(tr('Background image'))}</label>
      <div class="row" style="gap:6px;">
        <button id="btn-ntp-bg" class="btn-secondary btn-sm">${escapeHtml(tr('Choose image…'))}</button>
        ${s.ntp_bg_enabled ? `<button id="btn-ntp-bg-clear" class="btn-ghost btn-sm">${escapeHtml(tr('Remove'))}</button>` : ''}
      </div>
      <label class="field-label">${escapeHtml(tr('Background dim'))} <span id="ntp-dim-val">${s.ntp_bg_dim ?? 35}%</span></label>
      <input id="set-ntp-dim" type="range" min="0" max="85" step="5" value="${s.ntp_bg_dim ?? 35}" />
    </div>

    <div class="card settings-card" data-keywords="translate translation online google on-device language">
      <span class="settings-section-tag">${escapeHtml(tr('Translation'))}</span>
      <strong>${escapeHtml(tr('Translation'))}</strong>
      <div class="muted" style="font-size:12px;">Pages are translated on this device first; nothing leaves your computer.</div>
      <label class="switch-row"><span>${escapeHtml(tr('Allow online translation when on-device translation is unavailable'))}</span><input id="set-tr-online" type="checkbox" ${s.translate_online_enabled ? 'checked' : ''} /></label>
    </div>

    <div class="card settings-card" data-keywords="audio sound output speaker headphones device">
      <span class="settings-section-tag">${escapeHtml(tr('Audio Output'))}</span>
      <strong>${escapeHtml(tr('Audio Output'))}</strong>
      <select id="set-audio-out"><option value="">${escapeHtml(tr('System default'))}</option></select>
      <div class="muted" style="font-size:12px;">${escapeHtml(tr(win ? 'Applies live to tabs on Windows (right-click a tab audio icon for per-tab routing).' : 'Applies to all tabs after a restart.'))}</div>
      ${win ? `<button id="btn-sound-settings" class="btn-ghost btn-sm" style="margin-top:4px;">${escapeHtml(tr('Open Windows sound settings'))}</button>` : ''}
    </div>

    ${win && !ghost ? `
    <div class="card settings-card" data-keywords="extensions addons plugins chrome web store opera edge">
      <span class="settings-section-tag">${escapeHtml(tr('Extensions'))}</span>
      <strong>${escapeHtml(tr('Extensions'))}</strong>
      <label class="switch-row"><span>${escapeHtml(tr('Enable extensions'))}</span><input id="set-ext-on" type="checkbox" ${s.extensions_enabled !== false ? 'checked' : ''} /></label>
      <button id="btn-manage-ext" class="btn-secondary btn-sm">${escapeHtml(tr('Manage extensions'))}</button>
    </div>` : ''}

    ${!ghost ? `
    <div class="card settings-card" data-keywords="mods gaming ai hub deals free games ollama comfyui">
      <span class="settings-section-tag">${escapeHtml(tr('Mods'))}</span>
      <strong>${escapeHtml(tr('Mods'))}</strong>
      <div class="muted" style="font-size:12px;">Optional add-ons. Each one pins its own tab and only uses the network while that tab is open.</div>
      <label class="switch-row"><span>🎮 ${escapeHtml(tr('Gaming Hub'))}</span><input class="mod-toggle" data-mod="gaming" type="checkbox" ${mods.includes('gaming') ? 'checked' : ''} /></label>
      <label class="switch-row"><span>🤖 ${escapeHtml(tr('AI Hub'))}</span><input class="mod-toggle" data-mod="ai" type="checkbox" ${mods.includes('ai') ? 'checked' : ''} /></label>
      <label class="switch-row"><span>🎬 ${escapeHtml(tr('Movie Hub'))}</span><input class="mod-toggle" data-mod="movies" type="checkbox" ${mods.includes('movies') ? 'checked' : ''} /></label>
      <button id="btn-whats-new" class="btn-ghost btn-sm">✨ ${escapeHtml(tr("What's New"))}</button>
    </div>` : ''}

    <div class="card settings-card" data-keywords="backup restore export import settings json bookmarks html">
      <span class="settings-section-tag">${escapeHtml(tr('Backup & Restore'))}</span>
      <strong>${escapeHtml(tr('Backup & Restore'))}</strong>
      <div class="muted" style="font-size:12px;">${escapeHtml(tr('Settings files never contain passwords, history or cookies.'))}</div>
      <div class="row" style="gap:6px;flex-wrap:wrap;">
        <button id="btn-set-export" class="btn-secondary btn-sm">${escapeHtml(tr('Export settings'))}</button>
        <button id="btn-set-import" class="btn-secondary btn-sm">${escapeHtml(tr('Import settings'))}</button>
        <button id="btn-bm-import2" class="btn-ghost btn-sm">${escapeHtml(tr('Import bookmarks'))}</button>
        <button id="btn-bm-export2" class="btn-ghost btn-sm">${escapeHtml(tr('Export bookmarks'))}</button>
      </div>
    </div>
  `;
}

function featureCollect(s) {
  const val = (id, d) => { const el = document.getElementById(id); return el ? el.value : d; };
  const chk = (id, d) => { const el = document.getElementById(id); return el ? el.checked : d; };
  const out = {
    ui_language: val('set-ui-lang', s.ui_language || 'en'),
    download_dir: val('set-dl-dir', s.download_dir || ''),
    ask_download_location: chk('set-dl-ask', Boolean(s.ask_download_location)),
    switch_to_new_tabs: chk('set-switch-tabs', s.switch_to_new_tabs !== false),
    middle_click_open_in_background: chk('set-middle-bg', s.middle_click_open_in_background !== false),
    ntp_show_clock: chk('set-ntp-clock', true),
    ntp_show_date: chk('set-ntp-date', true),
    ntp_show_search: chk('set-ntp-search', true),
    ntp_show_speed_dial: chk('set-ntp-sd', true),
    ntp_show_greeting: chk('set-ntp-greet', false),
    ntp_greeting_name: val('set-ntp-name', '').trim().slice(0, 40),
    ntp_bg_dim: parseInt(val('set-ntp-dim', s.ntp_bg_dim ?? 35), 10) || 0,
    translate_online_enabled: chk('set-tr-online', Boolean(s.translate_online_enabled)),
    extensions_enabled: chk('set-ext-on', s.extensions_enabled !== false),
  };
  const audio = document.getElementById('set-audio-out');
  if (audio) out.audio_output_device = audio.value;
  return out;
}

const LITE_VALUES = { sleep_timeout_minutes: 3, tab_hover_previews: false, ui_sounds_enabled: false, hover_converter_enabled: false };

async function setPerfMode(mode) {
  const s = snapshot.settings;
  let next = { ...s, perf_mode: mode };
  if (mode === 'lite') {
    if (s.perf_mode !== 'lite') {
      const saved = { sleep_timeout_minutes: s.sleep_timeout_minutes, tab_hover_previews: s.tab_hover_previews, ui_sounds_enabled: s.ui_sounds_enabled, hover_converter_enabled: s.hover_converter_enabled, ram_limit_mb: s.ram_limit_mb };
      try { localStorage.setItem('moon_custom_perf', JSON.stringify(saved)); } catch (_) {}
    }
    next = { ...next, ...LITE_VALUES, ram_limit_mb: (!s.ram_limit_mb || s.ram_limit_mb > 1536) ? 1536 : s.ram_limit_mb };
  } else {
    try {
      const saved = JSON.parse(localStorage.getItem('moon_custom_perf') || 'null');
      if (saved && typeof saved === 'object') next = { ...next, ...saved };
    } catch (_) {}
  }
  applySnapshot(await invoke('update_settings', { settings: next }));
}

function bindFeatureSettings(body, s, collect) {
  const on = (id, ev, fn) => { const el = body.querySelector('#' + id); if (el) el.addEventListener(ev, fn); };
  const saveNow = async (extra = {}) => applySnapshot(await invoke('update_settings', { settings: { ...collect(), ...extra } }));

  on('set-ui-lang', 'change', () => saveNow());
  on('btn-dl-dir', 'click', async () => {
    const dir = await pickFile(undefined, true);
    if (dir) { body.querySelector('#set-dl-dir').value = dir; saveNow({ download_dir: dir }); }
  });
  on('btn-dl-dir-reset', 'click', () => { body.querySelector('#set-dl-dir').value = ''; saveNow({ download_dir: '' }); });
  body.querySelectorAll('.seg-btn[data-perf]').forEach(b => b.addEventListener('click', () => setPerfMode(b.dataset.perf)));
  on('set-ntp-dim', 'input', (e) => { const v = document.getElementById('ntp-dim-val'); if (v) v.textContent = e.target.value + '%'; });
  on('btn-ntp-bg', 'click', async () => {
    const path = await pickFile([{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }]);
    if (!path) return;
    try { ntpBgLoaded = false; applySnapshot(await invoke('set_ntp_background', { path })); showToast(tr('Background updated')); } catch (e) { showToast(String(e)); }
  });
  on('btn-ntp-bg-clear', 'click', async () => { ntpBgData = null; ntpBgLoaded = true; applySnapshot(await invoke('clear_ntp_background')); });
  on('btn-sound-settings', 'click', () => invoke('open_sound_settings').catch(e => showToast(String(e))));
  const audioSel = body.querySelector('#set-audio-out');
  if (audioSel && featIsWindows()) { audioSel.addEventListener('change', async () => {
    await invoke('apply_global_audio_output', { device: audioSel.value }).catch(() => {});
    const tab = activeTab();
    const problem = tab ? await audioOutputProblem(tab.id) : '';
    if (problem) showToast(problem);
  }); }
  if (audioSel) {
    invoke('list_audio_outputs').then(list => {
      for (const d of list || []) {
        const o = document.createElement('option');
        o.value = d.id; o.textContent = d.name;
        if (d.id === s.audio_output_device) o.selected = true;
        audioSel.appendChild(o);
      }
      if (s.audio_output_device && !(list || []).some(d => d.id === s.audio_output_device)) {
        const o = document.createElement('option');
        o.value = s.audio_output_device; o.textContent = s.audio_output_device; o.selected = true;
        audioSel.appendChild(o);
      }
    }).catch(() => {});
  }
  on('btn-manage-ext', 'click', () => togglePanel('extensions'));
  body.querySelectorAll('.mod-toggle').forEach(cb => cb.addEventListener('change', async () => {
    try { applySnapshot(await invoke('set_mod_enabled', { name: cb.dataset.mod, enabled: cb.checked })); } catch (e) { showToast(String(e)); }
  }));
  on('btn-whats-new', 'click', () => openInternalPage('moon://whatsnew'));
  on('btn-set-export', 'click', async () => {
    const path = await pickSavePath('moonbrowser-settings.json', [{ name: 'JSON', extensions: ['json'] }]);
    if (!path) return;
    try { await invoke('export_settings', { path }); showToast(tr('Settings exported')); } catch (e) { showToast(String(e)); }
  });
  on('btn-set-import', 'click', async () => {
    const path = await pickFile([{ name: 'JSON', extensions: ['json'] }]);
    if (!path) return;
    try {
      const imported = await invoke('import_settings', { path });
      applySnapshot(await invoke('update_settings', { settings: imported }));
      showToast(tr('Settings imported'));
    } catch (e) { showToast(String(e)); }
  });
  on('btn-bm-import2', 'click', () => { bmMgr.folder = null; togglePanel('bookmarks'); setTimeout(() => { const b = document.getElementById('bm-import'); if (b) b.click(); }, 50); });
  on('btn-bm-export2', 'click', () => { bmMgr.folder = null; togglePanel('bookmarks'); });
}

// ---------------------------------------------------------------------------
// New Tab customization
// ---------------------------------------------------------------------------

function greetingText(name) {
  const h = new Date().getHours();
  const g = tr(h < 5 ? 'Good night' : h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening');
  return name ? `${g}, ${name}` : g;
}

function applyNtpCustomization() {
  const s = snapshot.settings;
  const view = document.getElementById('ntp-view');
  const show = (sel, on) => { const el = view.querySelector(sel); if (el) el.classList.toggle('hidden', !on); };
  show('#ntp-clock', s.ntp_show_clock !== false);
  show('#ntp-date', s.ntp_show_date !== false);
  show('.ntp-search-wrap', s.ntp_show_search !== false);
  show('#ntp-sd-grid', s.ntp_show_speed_dial !== false);
  let greet = view.querySelector('#ntp-greeting');
  if (s.ntp_show_greeting) {
    if (!greet) {
      greet = document.createElement('div');
      greet.id = 'ntp-greeting';
      greet.className = 'ntp-greeting';
      greet.setAttribute('data-no-i18n', '');
      view.querySelector('.ntp-container').prepend(greet);
    }
    greet.textContent = greetingText(s.ntp_greeting_name || '');
  } else if (greet) greet.remove();

  if (!view.querySelector('#btn-ntp-customize')) {
    const b = document.createElement('button');
    b.id = 'btn-ntp-customize';
    b.className = 'ntp-customize';
    b.title = 'Customize New Tab';
    b.textContent = '✎';
    b.addEventListener('click', () => openSettingsPage('appearance', 'new tab'));
    view.appendChild(b);
  }

  const dim = Math.max(0, Math.min(85, s.ntp_bg_dim ?? 35)) / 100;
  if (s.ntp_bg_enabled && !snapshot.is_ghost_window) {
    if (!ntpBgLoaded) {
      ntpBgLoaded = true;
      invoke('get_ntp_background').then(d => { ntpBgData = d || null; if (d) applyNtpCustomization(); }).catch(() => {});
    }
    if (ntpBgData) {
      view.style.backgroundImage = `linear-gradient(rgba(0,0,0,${dim}), rgba(0,0,0,${dim})), url("${ntpBgData}")`;
      view.classList.add('has-bg');
      return;
    }
  }
  view.style.backgroundImage = '';
  view.classList.remove('has-bg');
}

// ---------------------------------------------------------------------------
// Internal pages: What's New, Gaming Hub, AI Hub
// ---------------------------------------------------------------------------

function openInternalPage(url) {
  const existing = snapshot.tabs.find(t => t.url === url && !t.incognito);
  if (existing) invoke('switch_tab', { tabId: existing.id }).then(applySnapshot);
  else invoke('create_tab', { url, incognito: false }).then(applySnapshot);
}

function renderInternalHub() {
  const view = document.getElementById('hub-view');
  if (!view) return;
  const tab = activeTab();
  const url = tab && !snapshot.secondary_tab_id ? tab.url : '';
  const isHub = url === 'moon://whatsnew' || url === 'moon://gaming' || url === 'moon://ai' || url === 'moon://movies' || url === 'moon://settings' || url === 'moon://bookmarks';
  view.classList.toggle('hidden', !isHub);
  if (!isHub) {
    view.classList.remove('settings-mode');
    if (hubRenderedKey) { view.innerHTML = ''; hubRenderedKey = ''; }
    return;
  }
  if (url !== 'moon://settings') view.classList.remove('settings-mode');
  const key = url === 'moon://settings'
    ? 'moon://settings|' + uiLang() + '|' + snapshot.is_default_browser + '|' + (snapshot.settings.enabled_mods || []).join(',') + '|' + (snapshot.settings.ntp_bg_enabled ? 1 : 0) + '|' + (snapshot.settings.perf_mode || '') + '|' + (snapshot.settings.active_profile || 'minimal') + '|' + (snapshot.settings.active_profiles || []).join(',') + '|' + (snapshot.settings.custom_profiles || []).length
    : url === 'moon://bookmarks'
      ? 'moon://bookmarks|' + uiLang() + '|' + ((snapshot.bookmarks || []).length)
      : url + '|' + uiLang() + '|' + (snapshot.settings.enabled_mods || []).join(',');
  if (hubRenderedKey === key) return;
  hubRenderedKey = key;
  const hubMod = url === 'moon://gaming' ? 'gaming' : url === 'moon://ai' ? 'ai' : url === 'moon://movies' ? 'movies' : '';
  if (hubMod && !(snapshot.settings.enabled_mods || []).includes(hubMod)) {
    const hubTitle = hubMod === 'ai' ? 'AI Hub' : hubMod === 'movies' ? 'Movie Hub' : 'Gaming Hub';
    view.innerHTML = `<div class="hub-wrap"><div class="card"><h3>${escapeHtml(tr(hubTitle))}</h3><p class="muted">${escapeHtml(tr('This hub is turned off. Enable it in Settings.'))}</p></div></div>`;
    return;
  }
  if (url === 'moon://settings') renderFullSettingsPage(view);
  else if (url === 'moon://bookmarks') renderFullBookmarkManager(view);
  else if (url === 'moon://whatsnew') renderWhatsNew(view);
  else if (url === 'moon://gaming') renderGamingHub(view);
  else if (url === 'moon://movies') renderMovieHub(view);
  else renderAiHub(view);
}

function renderWhatsNew(view) {
  const v = escapeHtml(snapshot.app_version || '');
  const items = [
    ['🛡️', 'Optional Microsoft SmartScreen (Windows)', 'SmartScreen is now off unless you turn it on in Settings → Privacy & Shields, because it sends the addresses you visit to Microsoft. It never runs in Ghost Windows. Moon SafeGuard keeps checking for phishing and malware locally.'],
    ['🎧', 'Working audio output picker (Windows)', 'Choose a speaker or headset for one tab or for the whole browser. Websites cannot see your device names unless you gave them the microphone.'],
    ['📡', 'Sound in Discord streams (Windows)', 'People watching your MoonBrowser window in a stream can now hear page sound, and the picture keeps moving when other windows cover it.'],
    ['⬇️', 'Live download progress', 'Active downloads show real progress and finished ones are marked complete. On Windows, the extra built-in downloads popup no longer appears.'],
    ['🧷', 'No gap in fingerprinting protection (Windows)', 'Pages opened at the moment you change a privacy setting now keep their protection.'],
    ['🔐', 'Safer autofill, popups & middle-clicks', 'Saved logins fill only after you interact with a login field, script-started popups are blocked, and pages can no longer fake a middle-click to open tabs.'],
    ['🗂️', 'Container-tab privacy & missing-tab fixes (Windows)', 'Container tabs follow the same WebRTC, cookie, proxy and DNS settings as normal tabs, and the tab strip scrolls to new tabs.'],
    ['🧰', 'Docked Developer Tools (Windows)', 'Press F12 to open Elements, Console, Network and Storage beside the page.'],
    ['🛠️', 'Windows Auto-Updater Hotfix', 'Update and Restart now finishes reliably on Windows: a detached helper keeps running after the browser closes, waits for the program file to unlock, falls back to the interactive setup if silent install fails, and always reopens MoonBrowser afterward.'],
    ['⚡', 'Major Memory & Efficiency Upgrade', 'Up to 5.9x lower active multi-tab RAM, 15.6x lower minimized RAM, and 19.4x lower idle RAM via native Windows Efficiency Mode for background tabs, fast lossless background tab suspension, and a leaner engine footprint.'],
    ['🔖', 'Smart Bookmarks, Local Favicons & Speed Dial Sync', 'Full-page moon://bookmarks Manager (Ctrl+Shift+O) with drag-and-drop folders, one-click Auto-Organize, 100% local visit usage % badges, interactive unused-bookmark cleanup, direct-origin local favicons, and automatic Speed Dial population on import.'],
    ['🌐', 'Opt-In Custom DNS (DoH) & VPN/Proxy Routing', 'Strictly off by default in Settings → Privacy & Shields. Supports Cloudflare, Quad9, Mullvad, AdGuard, custom HTTPS DoH endpoints, local VPN/Tor SOCKS5 bridges, and custom proxies with bypass lists and one-click leak check.'],
    ['🧩', 'Tab-Strip Reliability Fix', 'Newly opened background tabs on heavy pages stay visible immediately without getting overwritten by stale snapshots.'],
    ['\uD83D\uDD04', 'One-click verified auto-updater', 'Check and install updates directly from Settings \u2192 About with fail-closed Ed25519 + SHA-256 verification on Windows and Linux.'],
    ['\uD83D\uDCD6', 'Dark Reader Mode & Tab Media Popover', 'Clean dark reading view with typography controls, plus per-tab volume slider, mute, and Picture-in-Picture controls.'],
    ['\uD83D\uDEE1\uFE0F', 'Custom Filter Lists & Element Picker', 'Subscribe to custom adblock filter lists (HTTPS-only with SSRF protection) and hide page elements with a visual picker.'],
    ['\uD83D\uDDC2\uFE0F', 'Workspaces, Tab Groups & Container Tabs', 'Organize tabs into auto-sleeping Workspaces, collapsible color-coded Tab Groups, and isolated Container Tabs.'],
    ['\u2699\uFE0F', 'Userscripts (.user.js) & Opt-In LAN Sync Discovery', 'Run lightweight local userscripts on Desktop and Android, and optionally remember paired LAN Sync devices with HMAC-authenticated discovery.'],
    ['\uD83D\uDD12', 'Security, i18n & Memory Hardening', 'Auto-zeroizing Vault keys, strict download filename sanitization, Android FLAG_SECURE Ghost/Vault isolation, 100% 12-language parity, and leaner idle RAM (~210 MB).'],
    ['\u2B50', 'Single-row bookmarks bar', 'Bookmarks now stay on one tidy row with custom folder icons. When there are too many, a \u00BB arrow opens a drop-down of the remaining bookmarks, and folders open as dark drop-down menus.'],
    ['\uD83D\uDDB1\uFE0F', 'Roomier right-click menus', 'Dark, full-size right-click menus with shortcut hints: Search, Search in new window, Translate page or selection, Save as, Save as PDF, Create QR code, View page source, Inspect element and Console.'],
    ['\uD83D\uDDC2\uFE0F', 'Open middle-clicked links in background', 'Middle-click links and bookmarks to open them in background tabs while you stay on the current page. Turn it on or off in Settings \u2192 Tabs & Navigation.'],
    ['👤', 'Stackable User Profiles', 'Pick Minimal, Gamer, AI Hobbyist, Movie Geek, Developer or Focus & Reader — or stack multiple profiles at once. Every feature can still be toggled individually, and anything off uses zero resources.'],
    ['🧱', 'Custom Profiles & Modding', 'Bundle your own mix of built-in features, hubs, RAM budgets and installed extensions/mods, and import or export profiles as JSON in Settings → Profiles.'],
    ['🎬', 'Movie Hub (opt-in)', 'Fixed, locked Movie Hub page that picks a fresh daily random movie across 10 genres (120 curated films) with Shuffle, Watch Trailer and Where to Watch. Off by default.'],
    ['🧪', '6 zero-overhead profile tools', 'Cinema Lights-Off Dimmer (Alt+L), Per-Tab Audio Boost (100%–200%), Game Audio Focus, Dark Reader Mode, Dark JSON Formatter and Copy Page as Markdown — zero scripts or RAM when off.'],
    ['🌐', '12 interface languages', 'English, Türkçe, Español, 日本語, 简体中文, हिन्दी, Deutsch, Français, Português, Русский, 한국어 and Italiano. Pick yours in Settings → Language.'],
    ['📚', 'Organized bookmarks', 'The bookmarks bar now shows folders as drop-down menus. A new manager lets you search, edit, move, rename and reorder, and import or export HTML/JSON.'],
    ['⬇️', 'Download location', 'Choose your download folder, or have MoonBrowser ask where to save each file (Windows).'],
    ['🖼️', 'Custom New Tab', 'Show or hide the clock, date, search and shortcuts, add a greeting, and set your own background image.'],
    ['🌐', 'Private translation', 'Right-click → Translate page. Pages are translated on your device; online translation is opt-in.'],
    ['🧩', 'Extensions', 'Install extensions from popular extension stores by pasting a link, or from a file (Windows).'],
    ['⚡', 'Performance modes', 'Lite mode keeps RAM and CPU as low as possible. Custom keeps your own settings.'],
    ['🎮', 'Gaming Hub mod', 'Free games and deals from GamerPower and CheapShark in one pinned tab.'],
    ['🤖', 'AI Hub mod', 'Set up local AI (Ollama, ComfyUI), download models and chat. Everything runs on your PC.'],
    ['🪟', 'Tab dragging', 'Drag tabs to reorder them. On Windows, drag a tab out of the bar to open it in its own window, or drop it back onto the main window.'],
    ['💾', 'Backup & Restore', 'Export and import your settings as JSON. Passwords and history are never included.'],
    ['🔊', 'Audio output', 'Choose where MoonBrowser plays sound (Linux), or jump straight to Windows per-app sound settings.'],
  ];
  view.innerHTML = `
    <div class="hub-wrap">
      <div class="hub-head"><div class="hub-crest">✨</div><div><h1>${escapeHtml(tr("What's New"))}</h1><p class="muted" data-no-i18n>MoonBrowser v${v}</p></div></div>
      <div class="wn-grid" data-no-i18n>
        ${items.map(([i, t, d]) => `<div class="wn-card"><div class="wn-ico">${i}</div><div><strong>${escapeHtml(t)}</strong><p>${escapeHtml(d)}</p></div></div>`).join('')}
      </div>
      <div class="row" style="gap:8px;justify-content:center;margin-top:8px;">
        <button class="btn-primary" id="wn-settings">${escapeHtml(tr('Settings'))}</button>
        <button class="btn-ghost" id="wn-close">${escapeHtml(tr('Close'))}</button>
      </div>
    </div>`;
  view.querySelector('#wn-settings').addEventListener('click', () => openSettingsPage());
  view.querySelector('#wn-close').addEventListener('click', () => { const t = activeTab(); if (t) invoke('close_tab', { tabId: t.id }).then(applySnapshot); });
}

const GAMING_TABS = [['free', 'Free Games'], ['deals', 'Deals'], ['top', 'Top Rated'], ['new', 'New Releases']];


const MOVIE_GENRES = [
  { id: 'action', ico: '💥', name: 'Action', films: [
    { t: 'Mad Max: Fury Road', y: 2015, m: '120 min', r: '8.1', d: 'In a post-apocalyptic wasteland, a woman rebels against a tyrannical ruler in search of her homeland.' },
    { t: 'John Wick', y: 2014, m: '101 min', r: '7.4', d: 'A retired hitman returns to the underworld after gangsters steal his car and take what matters most.' },
    { t: 'Die Hard', y: 1988, m: '132 min', r: '8.2', d: 'An NYPD officer fights to save hostages trapped inside a Los Angeles skyscraper on Christmas Eve.' },
    { t: 'The Dark Knight', y: 2008, m: '152 min', r: '9.0', d: 'Batman faces his greatest psychological and physical test when the Joker unleashes chaos on Gotham.' },
    { t: 'Top Gun: Maverick', y: 2022, m: '130 min', r: '8.2', d: 'After thirty years as a top aviator, Maverick trains a detachment of graduates for an impossible mission.' },
    { t: 'Mission: Impossible – Fallout', y: 2018, m: '147 min', r: '7.7', d: 'Ethan Hunt and his IMF team race against time after a mission goes dangerously wrong.' },
    { t: 'Terminator 2: Judgment Day', y: 1991, m: '137 min', r: '8.6', d: 'A reprogrammed cyborg must protect a young boy from a relentless shape-shifting assassin.' },
    { t: 'Casino Royale', y: 2006, m: '144 min', r: '8.0', d: 'After earning 00 status, James Bond enters a high-stakes poker game to bankrupt a terrorist financier.' },
    { t: 'The Raid: Redemption', y: 2011, m: '101 min', r: '7.6', d: 'An elite tactical squad becomes trapped inside a high-rise tenement run by a ruthless crime lord.' },
    { t: 'Gladiator', y: 2000, m: '155 min', r: '8.5', d: 'A betrayed Roman general rises through the ranks of the arena to avenge his family and emperor.' },
    { t: 'Edge of Tomorrow', y: 2014, m: '113 min', r: '7.9', d: 'A soldier fighting an alien invasion relives the same brutal combat day over and over.' },
    { t: 'Heat', y: 1995, m: '170 min', r: '8.3', d: 'A master thief and a relentless LAPD detective lock horns in a high-stakes game of cat and mouse.' },
  ]},
  { id: 'scifi', ico: '🚀', name: 'Sci-Fi', films: [
    { t: 'Interstellar', y: 2014, m: '169 min', r: '8.7', d: "A team of explorers travels through a wormhole in space to secure humanity's survival." },
    { t: 'Blade Runner 2049', y: 2017, m: '164 min', r: '8.0', d: 'A young blade runner unearths a long-buried secret that could plunge society into chaos.' },
    { t: 'Dune: Part Two', y: 2024, m: '166 min', r: '8.5', d: 'Paul Atreides unites with the Fremen on Arrakis while seeking revenge against those who destroyed his family.' },
    { t: 'Arrival', y: 2016, m: '116 min', r: '7.9', d: 'A linguist works with the military to decipher the language of mysterious alien visitors.' },
    { t: 'The Matrix', y: 1999, m: '136 min', r: '8.7', d: 'A hacker learns the shocking truth about reality and joins a rebellion against its machine controllers.' },
    { t: 'Ex Machina', y: 2014, m: '108 min', r: '7.7', d: 'A young programmer is selected to evaluate the human qualities of a breathtaking humanoid AI.' },
    { t: 'Inception', y: 2010, m: '148 min', r: '8.8', d: 'A thief who steals corporate secrets through dream-sharing tech is tasked with planting an idea.' },
    { t: 'The Martian', y: 2015, m: '144 min', r: '8.0', d: 'Stranded alone on Mars, an astronaut uses ingenuity and science to survive and signal Earth.' },
    { t: 'District 9', y: 2009, m: '112 min', r: '7.9', d: 'An extraterrestrial race forced to live in slum-like conditions on Earth finds an unlikely ally.' },
    { t: 'Children of Men', y: 2006, m: '109 min', r: '7.9', d: 'In a chaotic future where humanity can no longer reproduce, a disillusioned man escorts a miracle.' },
    { t: '2001: A Space Odyssey', y: 1968, m: '149 min', r: '8.3', d: 'After discovering a mysterious monolith, a crew journeys toward Jupiter with an intelligent computer.' },
    { t: 'Everything Everywhere All at Once', y: 2022, m: '139 min', r: '7.8', d: 'A laundromat owner must connect with parallel-universe versions of herself to save existence.' },
  ]},
  { id: 'thriller', ico: '🕵️', name: 'Thriller', films: [
    { t: 'Parasite', y: 2019, m: '132 min', r: '8.5', d: 'Greed and class discrimination threaten a newly formed symbiotic relationship between two families.' },
    { t: 'Prisoners', y: 2013, m: '153 min', r: '8.2', d: 'When two young girls vanish, a desperate father takes matters into his own hands as a detective investigates.' },
    { t: 'Se7en', y: 1995, m: '127 min', r: '8.6', d: 'Two detectives hunt a calculating serial killer who uses the seven deadly sins as his motif.' },
    { t: 'Shutter Island', y: 2010, m: '138 min', r: '8.2', d: 'A U.S. Marshal investigates a disappearance at a remote psychiatric facility with dark secrets.' },
    { t: 'Nightcrawler', y: 2014, m: '117 min', r: '7.8', d: 'A driven drifter discovers the cutthroat world of late-night crime journalism in Los Angeles.' },
    { t: 'Gone Girl', y: 2014, m: '149 min', r: '8.1', d: 'When his wife suddenly disappears, a husband becomes the prime suspect under intense media scrutiny.' },
    { t: 'Sicario', y: 2015, m: '121 min', r: '7.7', d: 'An idealistic FBI agent is enlisted in an escalating covert operation along the U.S.–Mexico border.' },
    { t: 'No Country for Old Men', y: 2007, m: '122 min', r: '8.2', d: 'Violence and mayhem ensue after a hunter stumbles upon a suitcase full of cash in the Texas desert.' },
    { t: 'Memento', y: 2000, m: '113 min', r: '8.4', d: "A man with short-term memory loss uses Polaroids and tattoos to hunt down his wife's killer." },
    { t: 'The Silence of the Lambs', y: 1991, m: '118 min', r: '8.6', d: 'A young FBI cadet seeks the help of an incarcerated psychiatrist to catch another serial killer.' },
    { t: 'Zodiac', y: 2007, m: '157 min', r: '7.7', d: "Reporters and detectives become obsessed with tracking down San Francisco's elusive Zodiac killer." },
    { t: 'Oldboy', y: 2003, m: '120 min', r: '8.3', d: 'After being inexplicably imprisoned for fifteen years, a man has five days to uncover why.' },
  ]},
  { id: 'comedy', ico: '😂', name: 'Comedy', films: [
    { t: 'The Grand Budapest Hotel', y: 2014, m: '99 min', r: '8.1', d: 'A legendary concierge and his lobby boy become entangled in the theft of a priceless painting.' },
    { t: 'Superbad', y: 2007, m: '113 min', r: '7.6', d: 'Two co-dependent high school seniors try to pull off one unforgettable party before graduation.' },
    { t: 'Shaun of the Dead', y: 2004, m: '99 min', r: '7.9', d: 'An aimless Londoner decides to turn his life around right as a zombie apocalypse breaks out.' },
    { t: 'Hot Fuzz', y: 2007, m: '121 min', r: '7.8', d: 'A hyper-efficient London cop is reassigned to a sleepy village hiding a bizarre conspiracy.' },
    { t: 'The Big Lebowski', y: 1998, m: '117 min', r: '8.1', d: 'Mistaken for a millionaire with the same name, an easygoing bowler gets dragged into a ransom plot.' },
    { t: 'Game Night', y: 2018, m: '100 min', r: '6.9', d: 'A group of competitive friends find themselves solving a real kidnapping during their weekly game night.' },
    { t: 'Knives Out', y: 2019, m: '130 min', r: '7.9', d: 'A sharp detective investigates the mysterious death of a wealthy crime novelist amid his scheming family.' },
    { t: 'Groundhog Day', y: 1993, m: '101 min', r: '8.0', d: 'A cynical weatherman finds himself mysteriously trapped reliving the exact same day in Punxsutawney.' },
    { t: 'Palm Springs', y: 2020, m: '90 min', r: '7.4', d: 'Two wedding guests discover they are stuck in a desert time loop and make the most of it.' },
    { t: 'Tropic Thunder', y: 2008, m: '107 min', r: '7.1', d: 'Pampered actors shooting a war movie are dropped into a real jungle conflict without realizing it.' },
    { t: 'In Bruges', y: 2008, m: '107 min', r: '7.9', d: 'Two hitmen hide out in a fairytale Belgian city while waiting for orders from their volatile boss.' },
    { t: 'The Nice Guys', y: 2016, m: '116 min', r: '7.4', d: 'A mismatched pair of 1970s private eyes investigate a missing person case in Los Angeles.' },
  ]},
  { id: 'horror', ico: '👻', name: 'Horror', films: [
    { t: 'Get Out', y: 2017, m: '104 min', r: '7.8', d: "A young photographer visits his girlfriend's family estate and uncovers a deeply disturbing secret." },
    { t: 'Hereditary', y: 2018, m: '127 min', r: '7.3', d: 'After the family matriarch passes away, a grieving household unravels terrifying ancestral secrets.' },
    { t: 'The Thing', y: 1982, m: '109 min', r: '8.2', d: 'An Antarctic research team is hunted by a shape-shifting alien that can imitate any of them.' },
    { t: 'Alien', y: 1979, m: '117 min', r: '8.5', d: 'The crew of a commercial spacecraft encounters a deadly lifeform after investigating a distress signal.' },
    { t: 'A Quiet Place', y: 2018, m: '90 min', r: '7.5', d: 'A family struggles to survive in total silence while blind creatures hunt by sound.' },
    { t: 'The Conjuring', y: 2013, m: '112 min', r: '7.5', d: 'Paranormal investigators help a family terrorized by a dark presence in their isolated farmhouse.' },
    { t: 'The Shining', y: 1980, m: '146 min', r: '8.4', d: 'A winter caretaker at an isolated mountain hotel descends into madness as sinister forces awaken.' },
    { t: 'It Follows', y: 2014, m: '100 min', r: '6.8', d: 'A young woman is relentlessly stalked by an eerie supernatural entity that never stops walking.' },
    { t: 'Train to Busan', y: 2016, m: '118 min', r: '7.6', d: 'Passengers aboard a high-speed train fight for survival as a sudden zombie outbreak sweeps Korea.' },
    { t: 'The Lighthouse', y: 2019, m: '109 min', r: '7.4', d: 'Two lighthouse keepers on a remote 1890s island slowly lose their grip on sanity.' },
    { t: 'Talk to Me', y: 2022, m: '95 min', r: '7.1', d: 'Friends discover how to conjure spirits using an embalmed hand until one pushes the thrill too far.' },
    { t: 'Sinister', y: 2012, m: '110 min', r: '6.8', d: "A true-crime writer finds a box of disturbing Super 8 home movies in his new house's attic." },
  ]},
  { id: 'drama', ico: '🎭', name: 'Drama', films: [
    { t: 'The Shawshank Redemption', y: 1994, m: '142 min', r: '9.3', d: 'Two imprisoned men bond over decades, finding solace and redemption through quiet resilience.' },
    { t: 'Whiplash', y: 2014, m: '106 min', r: '8.5', d: 'An ambitious jazz drummer pushes himself to the breaking point under a ruthless conservatory instructor.' },
    { t: 'Oppenheimer', y: 2023, m: '180 min', r: '8.3', d: 'The story of J. Robert Oppenheimer and his pivotal role in developing the atomic bomb.' },
    { t: 'Good Will Hunting', y: 1997, m: '126 min', r: '8.3', d: 'A brilliant but troubled janitor at MIT finds direction with the help of a compassionate therapist.' },
    { t: 'The Prestige', y: 2006, m: '130 min', r: '8.5', d: 'Two rival Victorian magicians engage in an obsessive battle to create the ultimate stage illusion.' },
    { t: 'The Social Network', y: 2010, m: '120 min', r: '7.8', d: 'The meteoric rise of a dorm-room website sparks lawsuits, betrayal, and a global tech revolution.' },
    { t: 'Fight Club', y: 1999, m: '139 min', r: '8.8', d: 'An insomniac office worker forms an underground club with a charismatic soap salesman.' },
    { t: 'Forrest Gump', y: 1994, m: '142 min', r: '8.8', d: 'A kind-hearted Alabama man unwittingly shapes defining moments of twentieth-century history.' },
    { t: 'There Will Be Blood', y: 2007, m: '158 min', r: '8.2', d: 'A ruthless silver miner turned oilman builds an empire at the cost of his humanity.' },
    { t: 'Past Lives', y: 2023, m: '106 min', r: '7.8', d: 'Two childhood sweethearts reunite in New York decades later, confronting destiny and choices made.' },
    { t: 'Green Book', y: 2018, m: '130 min', r: '8.2', d: 'A working-class bouncer becomes the driver for a world-class pianist on a 1962 concert tour.' },
    { t: '12 Angry Men', y: 1957, m: '96 min', r: '9.0', d: 'A lone juror challenges eleven others to reconsider the evidence in a tense murder trial.' },
  ]},
  { id: 'animation', ico: '🎨', name: 'Animation', films: [
    { t: 'Spider-Man: Into the Spider-Verse', y: 2018, m: '117 min', r: '8.4', d: 'Teenager Miles Morales becomes Spider-Man and teams up with heroes from alternate dimensions.' },
    { t: 'Spirited Away', y: 2001, m: '125 min', r: '8.6', d: 'A young girl wanders into a world of spirits and must find courage to free her parents.' },
    { t: 'WALL-E', y: 2008, m: '98 min', r: '8.4', d: 'A lonely waste-collecting robot on an abandoned Earth embarks on a cosmic journey for humanity.' },
    { t: 'Your Name.', y: 2016, m: '106 min', r: '8.4', d: 'Two strangers mysteriously begin swapping bodies across time and distance in modern Japan.' },
    { t: 'Coco', y: 2017, m: '105 min', r: '8.4', d: "An aspiring young musician enters the Land of the Dead to uncover his family's hidden story." },
    { t: 'How to Train Your Dragon', y: 2010, m: '98 min', r: '8.1', d: 'A young Viking befriends an injured Night Fury dragon and changes his village forever.' },
    { t: 'The Incredibles', y: 2004, m: '115 min', r: '8.0', d: 'A family of undercover superheroes is forced back into action to save the world.' },
    { t: 'Princess Mononoke', y: 1997, m: '134 min', r: '8.3', d: 'A cursed prince journeys west and is caught in a struggle between forest gods and an iron town.' },
    { t: 'Puss in Boots: The Last Wish', y: 2022, m: '102 min', r: '7.8', d: 'Down to his final life, the daring outlaw sets out to find the mythical Wishing Star.' },
    { t: 'Ratatouille', y: 2007, m: '111 min', r: '8.1', d: 'A rat with an extraordinary sense of taste forms an unlikely alliance with a kitchen worker in Paris.' },
    { t: 'Klaus', y: 2019, m: '96 min', r: '8.2', d: 'A spoiled postman stationed in a frozen Arctic town befriends a reclusive toymaker.' },
    { t: 'The Wild Robot', y: 2024, m: '102 min', r: '8.2', d: 'Shipwrecked on an uninhabited island, a service robot learns to adapt and raises an orphaned gosling.' },
  ]},
  { id: 'crime', ico: '🔍', name: 'Crime & Mystery', films: [
    { t: 'The Godfather', y: 1972, m: '175 min', r: '9.2', d: 'The aging patriarch of an organized crime dynasty transfers control of his empire to his reluctant son.' },
    { t: 'Goodfellas', y: 1990, m: '145 min', r: '8.7', d: 'The rise and fall of mob associate Henry Hill and his life inside the Lucchese crime family.' },
    { t: 'The Departed', y: 2006, m: '151 min', r: '8.5', d: 'An undercover cop and a mole in the police force attempt to identify each other in Boston.' },
    { t: 'The Usual Suspects', y: 1995, m: '106 min', r: '8.5', d: 'A lone survivor recounts the twisted events leading up to a fiery gun battle on a docked ship.' },
    { t: 'Memories of Murder', y: 2003, m: '132 min', r: '8.1', d: "In 1986 South Korea, provincial detectives struggle to solve the nation's first serial murders." },
    { t: 'L.A. Confidential', y: 1997, m: '138 min', r: '8.2', d: 'Three very different 1950s detectives uncover layers of corruption behind a brutal diner massacre.' },
    { t: 'Catch Me If You Can', y: 2002, m: '141 min', r: '8.1', d: 'A seasoned FBI agent pursues a brilliant teenage con artist who forged millions in checks.' },
    { t: 'Chinatown', y: 1974, m: '130 min', r: '8.1', d: 'A private detective hired to expose an adulterer stumbles into a web of deceit over Los Angeles water.' },
    { t: "Ocean's Eleven", y: 2001, m: '116 min', r: '7.7', d: 'Danny Ocean assembles an eleven-person crew to rob three Las Vegas casinos simultaneously.' },
    { t: 'Fargo', y: 1996, m: '98 min', r: '8.1', d: "A desperate car salesman's botched kidnapping scheme unravels under a sharp Minnesota police chief." },
    { t: 'Baby Driver', y: 2017, m: '113 min', r: '7.5', d: 'A music-obsessed getaway driver tries to break free from a crime boss after meeting his dream girl.' },
    { t: 'Glass Onion', y: 2022, m: '139 min', r: '7.1', d: "Detective Benoit Blanc travels to a tech billionaire's Greek island for a murder mystery party gone real." },
  ]},
  { id: 'fantasy', ico: '🐉', name: 'Fantasy', films: [
    { t: 'The Lord of the Rings: The Fellowship of the Ring', y: 2001, m: '178 min', r: '8.9', d: 'A young hobbit and eight companions embark on a quest to destroy the One Ring.' },
    { t: 'The Lord of the Rings: The Return of the King', y: 2003, m: '201 min', r: '9.0', d: 'Armies clash for Middle-earth as Frodo and Sam approach the fires of Mount Doom.' },
    { t: "Pan's Labyrinth", y: 2006, m: '118 min', r: '8.2', d: 'In post-war Spain, a bookish girl discovers a mysterious labyrinth guarded by an ancient faun.' },
    { t: 'The Princess Bride', y: 1987, m: '98 min', r: '8.0', d: 'A swashbuckling fairy tale of true love, sword fights, giants, and clever rescues.' },
    { t: 'Dungeons & Dragons: Honor Among Thieves', y: 2023, m: '134 min', r: '7.2', d: 'A charming bard and a band of unlikely adventurers pull off a heist to recover a lost relic.' },
    { t: 'Harry Potter and the Prisoner of Azkaban', y: 2004, m: '142 min', r: '7.9', d: "Harry's third year at Hogwarts darkens when a dangerous prisoner escapes Azkaban." },
    { t: 'Stardust', y: 2007, m: '127 min', r: '7.6', d: 'A young man crosses into a magical realm to retrieve a fallen star pursued by witches and princes.' },
    { t: 'Big Fish', y: 2003, m: '125 min', r: '8.0', d: "A son tries to separate myth from truth in his dying father's fantastical life stories." },
    { t: 'The Green Knight', y: 2021, m: '130 min', r: '6.6', d: "King Arthur's reckless nephew accepts a haunting challenge from an emerald-skinned stranger." },
    { t: 'Pirates of the Caribbean: The Curse of the Black Pearl', y: 2003, m: '143 min', r: '8.1', d: "A blacksmith teams up with eccentric pirate Jack Sparrow to rescue a kidnapped governor's daughter." },
    { t: "Howl's Moving Castle", y: 2004, m: '119 min', r: '8.2', d: "Cursed with an old body, a young hat-maker finds refuge inside a wizard's walking castle." },
    { t: 'The Shape of Water', y: 2017, m: '123 min', r: '7.3', d: 'In 1962, a lonely janitor at a high-security lab forms a bond with an amphibious creature.' },
  ]},
  { id: 'documentary', ico: '🎥', name: 'Documentary', films: [
    { t: 'Free Solo', y: 2018, m: '100 min', r: '8.1', d: "Follows climber Alex Honnold as he prepares to scale Yosemite's El Capitan without a rope." },
    { t: 'Apollo 11', y: 2019, m: '93 min', r: '8.1', d: 'Crafted entirely from archival 70mm footage and NASA audio of the 1969 Moon landing.' },
    { t: 'Jiro Dreams of Sushi', y: 2011, m: '81 min', r: '7.9', d: 'An intimate portrait of an 85-year-old Tokyo sushi master pursuing perfection every day.' },
    { t: 'My Octopus Teacher', y: 2020, m: '85 min', r: '8.1', d: 'A filmmaker forms an extraordinary year-long friendship with a wild octopus in a kelp forest.' },
    { t: 'Senna', y: 2010, m: '106 min', r: '8.5', d: 'The remarkable life, rivalry, and racing genius of Formula One champion Ayrton Senna.' },
    { t: '13th', y: 2016, m: '100 min', r: '8.2', d: 'Scholars and activists examine the intersection of race, justice, and mass incarceration in America.' },
    { t: "Won't You Be My Neighbor?", y: 2018, m: '94 min', r: '8.3', d: "An affectionate look at Fred Rogers' radical kindness and legacy in children's television." },
    { t: 'The Rescue', y: 2021, m: '107 min', r: '8.3', d: 'Chronicles the perilous 2018 cave rescue of twelve boys and their soccer coach in Thailand.' },
    { t: 'Fire of Love', y: 2022, m: '93 min', r: '7.6', d: 'Two fearless French volcanologists travel the globe capturing awe-inspiring eruptions together.' },
    { t: 'Inside Job', y: 2010, m: '109 min', r: '8.2', d: 'A sharp, thorough breakdown of the systemic forces behind the 2008 global financial crisis.' },
    { t: 'Searching for Sugar Man', y: 2012, m: '86 min', r: '8.2', d: 'Two South African fans set out to discover what happened to their mysterious musical hero.' },
    { t: 'March of the Penguins', y: 2005, m: '80 min', r: '7.5', d: 'Documents the astonishing annual journey of Emperor penguins across Antarctica to raise their young.' },
  ]},
];

let movieHubSalt = 0;

function movieDailySeed(dateStr, genreIdx, salt) {
  let h = 2166136261;
  const s = dateStr + '|' + genreIdx + '|' + salt;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0);
}

function renderMovieHub(view) {
  const now = new Date();
  const dateStr = now.getFullYear() + '-' + String(now.getMonth() + 1).padStart(2, '0') + '-' + String(now.getDate()).padStart(2, '0');
  const niceDate = now.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' });

  const renderCards = () => MOVIE_GENRES.map((g, idx) => {
    const pick = g.films[movieDailySeed(dateStr, idx, movieHubSalt) % g.films.length];
    const qTrailer = encodeURIComponent(pick.t + ' ' + pick.y + ' official trailer');
    const qWatch = encodeURIComponent(pick.t + ' ' + pick.y);
    return `<article class="movie-card">`
      + `<div class="movie-card-top"><span class="movie-genre-pill">${g.ico} ${escapeHtml(tr(g.name))}</span><span class="movie-rating">★ ${escapeHtml(pick.r)}</span></div>`
      + `<h3 class="movie-title">${escapeHtml(pick.t)}</h3>`
      + `<div class="movie-meta">${pick.y} · ${escapeHtml(pick.m)}</div>`
      + `<p class="movie-desc">${escapeHtml(pick.d)}</p>`
      + `<div class="movie-actions">`
      + `<button class="btn-primary btn-sm mv-open" data-url="https://www.youtube.com/results?search_query=${qTrailer}">▶ ${escapeHtml(tr('Watch Trailer'))}</button>`
      + `<button class="btn-secondary btn-sm mv-open" data-url="https://www.justwatch.com/us/search?q=${qWatch}">🍿 ${escapeHtml(tr('Where to Watch'))}</button>`
      + `</div></article>`;
  }).join('');

  view.innerHTML = `<div class="hub-wrap wide">`
    + `<div class="hub-head"><div class="hub-crest">🎬</div><div><h1>${escapeHtml(tr('Movie Hub'))}</h1>`
    + `<p class="muted">${escapeHtml(tr('One daily random movie pick from every genre'))} · ${escapeHtml(niceDate)}${movieHubSalt ? ' · ' + escapeHtml(tr('Shuffled')) : ''}</p></div>`
    + `<div class="row" style="margin-left:auto;gap:8px;">`
    + `${movieHubSalt ? '<button class="btn-ghost btn-sm" id="mv-today">📅 ' + escapeHtml(tr("Today's Picks")) + '</button>' : ''}`
    + `<button class="btn-primary btn-sm" id="mv-shuffle">🎲 ${escapeHtml(tr('Shuffle Picks'))}</button></div></div>`
    + `<div class="movie-grid" id="mv-grid">${renderCards()}</div></div>`;

  view.querySelector('#mv-shuffle').addEventListener('click', () => {
    movieHubSalt = (movieHubSalt + 1 + Math.floor(Math.random() * 97)) >>> 0;
    renderMovieHub(view);
  });
  const todayBtn = view.querySelector('#mv-today');
  if (todayBtn) todayBtn.addEventListener('click', () => { movieHubSalt = 0; renderMovieHub(view); });
  view.querySelectorAll('.mv-open').forEach(btn => {
    btn.addEventListener('click', () => {
      invoke('create_tab', { url: btn.dataset.url, incognito: false }).then(applySnapshot).catch(() => {});
    });
  });
}

function renderGamingHub(view) {
  view.innerHTML = `
    <div class="hub-wrap wide">
      <div class="hub-head"><div class="hub-crest">🎮</div><div><h1>${escapeHtml(tr('Gaming Hub'))}</h1>
        <p class="muted">Data from GamerPower and CheapShark, loaded only while this tab is open.</p></div>
        <button class="btn-ghost btn-sm" id="gh-refresh" style="margin-left:auto;">↻ ${escapeHtml(tr('Refresh'))}</button></div>
      <div class="seg-row" id="gh-tabs">${GAMING_TABS.map(([k, l]) => `<button class="seg-btn ${gamingKind === k ? 'active' : ''}" data-kind="${k}">${escapeHtml(tr(l))}</button>`).join('')}</div>
      <div id="gh-grid" class="gh-grid" data-no-i18n><p class="muted">${escapeHtml(tr('Loading…'))}</p></div>
    </div>`;
  view.querySelectorAll('#gh-tabs .seg-btn').forEach(b => b.addEventListener('click', () => {
    gamingKind = b.dataset.kind;
    view.querySelectorAll('#gh-tabs .seg-btn').forEach(x => x.classList.toggle('active', x === b));
    loadGaming(view, false);
  }));
  view.querySelector('#gh-refresh').addEventListener('click', () => loadGaming(view, true));
  loadGaming(view, false);
}

async function loadGaming(view, force) {
  const grid = view.querySelector('#gh-grid');
  const kind = gamingKind;
  if (!grid) return;
  let items = !force && gamingCache[kind];
  if (!items) {
    grid.innerHTML = `<p class="muted">${escapeHtml(tr('Loading…'))}</p>`;
    try { items = await invoke('gaming_feed', { kind }); gamingCache[kind] = items; } catch (e) {
      if (gamingKind === kind) grid.innerHTML = `<p class="muted">${escapeHtml(String(e))}</p>`;
      return;
    }
  }
  if (gamingKind !== kind || !document.body.contains(grid)) return;
  if (!items.length) { grid.innerHTML = '<p class="muted">Nothing to show right now.</p>'; return; }
  grid.innerHTML = items.map((g, i) => `
    <div class="gh-card" data-i="${i}" tabindex="0">
      ${g.image ? `<img loading="lazy" referrerpolicy="no-referrer" src="${escapeHtml(g.image)}" alt="" />` : '<div class="gh-noimg">🎮</div>'}
      <div class="gh-body">
        <div class="gh-title">${escapeHtml(g.title)}</div>
        <div class="gh-meta">${escapeHtml(g.store || g.platforms || '')}</div>
        <div class="gh-price">
          ${g.price ? `<span class="gh-now">${escapeHtml(g.price)}</span>` : ''}
          ${g.normal_price && g.normal_price !== g.price ? `<s class="muted">${escapeHtml(g.normal_price)}</s>` : ''}
          ${g.savings ? `<span class="gh-save">-${g.savings}%</span>` : ''}
          ${g.rating ? `<span class="gh-rate">★ ${escapeHtml(g.rating)}</span>` : ''}
        </div>
        ${g.ends ? `<div class="gh-ends muted">${escapeHtml(g.ends)}</div>` : ''}
      </div>
    </div>`).join('');
  grid.querySelectorAll('img').forEach(img => img.addEventListener('error', () => { img.replaceWith(Object.assign(document.createElement('div'), { className: 'gh-noimg', textContent: '🎮' })); }));
  const open = (card) => { const g = items[+card.dataset.i]; if (g && /^https:\/\//.test(g.url)) invoke('create_tab', { url: g.url, incognito: false }).then(applySnapshot); };
  grid.querySelectorAll('.gh-card').forEach(c => {
    c.addEventListener('click', () => open(c));
    c.addEventListener('keydown', (e) => { if (e.key === 'Enter') open(c); });
  });
}

const AI_SUGGESTED_MODELS = [
  { id: 'llama3.2', label: 'Llama 3.2 (Light)' },
  { id: 'phi4-mini', label: 'Phi-4 Mini (Light)' },
  { id: 'qwen2.5:7b', label: 'Qwen 2.5 7B (General)' },
  { id: 'qwen2.5-coder:7b', label: 'Qwen 2.5 Coder 7B' },
  { id: 'gemma3', label: 'Gemma 3 (General)' },
  { id: 'deepseek-r1:7b', label: 'DeepSeek R1 7B (Reasoning)' },
];

function loadAiPrefs() {
  try {
    const raw = localStorage.getItem('moon_ai_hub_prefs_v1');
    const p = raw ? JSON.parse(raw) : {};
    return {
      compact: Boolean(p.compact),
      showTools: p.showTools !== false,
      showModels: p.showModels !== false,
      showChat: p.showChat !== false,
      showShortcuts: p.showShortcuts !== false,
      shortcuts: Array.isArray(p.shortcuts) ? p.shortcuts.slice(0, 12) : [],
    };
  } catch (_) {
    return { compact: false, showTools: true, showModels: true, showChat: true, showShortcuts: true, shortcuts: [] };
  }
}

function saveAiPrefs(p) {
  try { localStorage.setItem('moon_ai_hub_prefs_v1', JSON.stringify(p)); } catch (_) {}
}

function renderAiHub(view) {
  const prefs = loadAiPrefs();
  view.innerHTML = `
    <div class="hub-wrap wide ${prefs.compact ? 'ai-compact' : ''}">
      <div class="hub-head"><div class="hub-crest">🤖</div><div><h1>${escapeHtml(tr('AI Hub'))}</h1>
        <p class="muted">Local AI that runs on your PC. MoonBrowser only talks to tools on this computer (127.0.0.1). Zero RAM/CPU cost when off.</p></div>
        <div class="row" style="margin-left:auto;gap:6px;">
          <button class="btn-ghost btn-sm" id="ai-refresh">↻ ${escapeHtml(tr('Refresh'))}</button>
          <button class="btn-ghost btn-sm" id="ai-customize">⚙ ${escapeHtml(tr('Customize'))}</button>
          <button class="btn-ghost btn-sm" id="ai-folder">📂 ${escapeHtml(tr('Open AI folder'))}</button>
        </div>
      </div>
      <div id="ai-prefs-drawer" class="card hidden" style="margin-bottom:12px;">
        <div class="row-between" style="flex-wrap:wrap;gap:10px;">
          <label class="row" style="gap:6px;"><input type="checkbox" id="ai-pref-tools" ${prefs.showTools ? 'checked' : ''}/> <span>${escapeHtml(tr('Local AI Tools'))}</span></label>
          <label class="row" style="gap:6px;"><input type="checkbox" id="ai-pref-models" ${prefs.showModels ? 'checked' : ''}/> <span>${escapeHtml(tr('Local Models'))}</span></label>
          <label class="row" style="gap:6px;"><input type="checkbox" id="ai-pref-shortcuts" ${prefs.showShortcuts ? 'checked' : ''}/> <span>${escapeHtml(tr('Custom Shortcuts'))}</span></label>
          <label class="row" style="gap:6px;"><input type="checkbox" id="ai-pref-chat" ${prefs.showChat ? 'checked' : ''}/> <span>${escapeHtml(tr('Chat'))}</span></label>
          <label class="row" style="gap:6px;"><input type="checkbox" id="ai-pref-compact" ${prefs.compact ? 'checked' : ''}/> <span>${escapeHtml(tr('Compact layout'))}</span></label>
        </div>
      </div>
      <section id="ai-sec-tools" class="${prefs.showTools ? '' : 'hidden'}">
        <h3>${escapeHtml(tr('Local AI Tools'))}</h3>
        <div id="ai-tools" class="ai-tools" data-no-i18n><p class="muted">${escapeHtml(tr('Loading…'))}</p></div>
      </section>
      <section id="ai-sec-models" class="${prefs.showModels ? '' : 'hidden'}">
        <div class="row-between"><h3>${escapeHtml(tr('Local Models'))} <span class="muted" style="font-size:12px;font-weight:400;">(Ollama + .gguf / .safetensors)</span></h3>
          <button class="btn-ghost btn-sm" id="ai-models-folder">📁 ${escapeHtml(tr('Open models folder'))}</button></div>
        <div id="ai-models" data-no-i18n></div>
        <div id="ai-local-files" style="margin-top:8px;" data-no-i18n></div>
      </section>
      <section id="ai-sec-shortcuts" class="${prefs.showShortcuts ? '' : 'hidden'}">
        <h3>${escapeHtml(tr('Custom Shortcuts'))}</h3>
        <div id="ai-shortcuts" class="card" data-no-i18n></div>
      </section>
      <section id="ai-sec-chat" class="${prefs.showChat ? '' : 'hidden'}">
        <h3>${escapeHtml(tr('Chat'))}</h3>
        <div class="ai-chat card">
          <div class="row" style="gap:6px;"><select id="ai-model" style="flex:1;" data-no-i18n></select></div>
          <div id="ai-log" class="ai-log" data-no-i18n></div>
          <div class="row" style="gap:6px;">
            <textarea id="ai-input" rows="2" style="flex:1;resize:vertical;" placeholder="Ask your local model…"></textarea>
            <button id="ai-send" class="btn-primary btn-sm">${escapeHtml(tr('Send'))}</button>
          </div>
        </div>
      </section>
    </div>`;
  view.querySelector('#ai-folder').addEventListener('click', () => invoke('open_ai_folder').catch(e => showToast(String(e))));
  view.querySelector('#ai-models-folder').addEventListener('click', () => invoke('open_ai_models_folder').catch(e => showToast(String(e))));
  view.querySelector('#ai-refresh').addEventListener('click', () => aiRefresh());
  view.querySelector('#ai-customize').addEventListener('click', () => {
    view.querySelector('#ai-prefs-drawer').classList.toggle('hidden');
  });
  const bindPref = (id, key, secId) => {
    const el = view.querySelector(id);
    if (!el) return;
    el.addEventListener('change', () => {
      const p = loadAiPrefs();
      p[key] = el.checked;
      saveAiPrefs(p);
      if (secId) view.querySelector(secId).classList.toggle('hidden', !el.checked);
      if (key === 'compact') view.querySelector('.hub-wrap').classList.toggle('ai-compact', el.checked);
    });
  };
  bindPref('#ai-pref-tools', 'showTools', '#ai-sec-tools');
  bindPref('#ai-pref-models', 'showModels', '#ai-sec-models');
  bindPref('#ai-pref-shortcuts', 'showShortcuts', '#ai-sec-shortcuts');
  bindPref('#ai-pref-chat', 'showChat', '#ai-sec-chat');
  bindPref('#ai-pref-compact', 'compact', null);

  view.querySelector('#ai-send').addEventListener('click', aiSend);
  view.querySelector('#ai-input').addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); aiSend(); } });
  renderAiShortcuts();
  renderAiLog();
  aiRefresh();
}

async function aiRefresh() {
  try { aiState.tools = await invoke('detect_ai_tools'); } catch (_) { aiState.tools = []; }
  try { aiState.models = await invoke('ollama_models'); } catch (_) { aiState.models = null; }
  try { aiState.localFiles = await invoke('scan_local_ai_models'); } catch (_) { aiState.localFiles = []; }
  renderAiTools();
  renderAiModels();
  renderAiLocalFiles();
}

function renderAiTools() {
  const box = document.getElementById('ai-tools');
  if (!box) return;
  const tools = aiState.tools || [];
  box.innerHTML = tools.map(t => {
    const prog = aiState.install[t.id];
    const status = t.running ? `<span class="ai-ok">● ${escapeHtml(tr('Running'))}</span>` : t.installed ? `<span class="muted">${escapeHtml(tr('Installed'))}</span>` : `<span class="muted">${escapeHtml(tr('Not installed'))}</span>`;
    return `<div class="ai-tool card" data-id="${escapeHtml(t.id)}">
      <div class="row-between"><strong>${escapeHtml(t.name)}</strong>${status}</div>
      <div class="muted" style="font-size:12px;">${escapeHtml(t.description)}</div>
      ${prog ? `<div class="muted" style="font-size:12px;">${escapeHtml(prog)}</div>` : ''}
      <div class="row" style="gap:6px;flex-wrap:wrap;">
        ${t.running && t.url ? `<button class="btn-primary btn-sm" data-act="open">${escapeHtml(tr('Open'))}</button>` : ''}
        ${t.installed && !t.running ? `<button class="btn-secondary btn-sm" data-act="launch">${escapeHtml(tr('Launch'))}</button>` : ''}
        ${!t.installed && !t.running && t.can_install ? `<button class="btn-secondary btn-sm" data-act="install">${escapeHtml(tr('Install'))}</button>` : ''}
        <button class="btn-ghost btn-sm" data-act="home">${escapeHtml(tr('Official page'))}</button>
      </div>
    </div>`;
  }).join('') || '<p class="muted">No tools found.</p>';
  box.querySelectorAll('.ai-tool').forEach(card => card.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-act]');
    if (!b) return;
    const t = tools.find(x => x.id === card.dataset.id);
    if (!t) return;
    if (b.dataset.act === 'open') invoke('create_tab', { url: t.url, incognito: false }).then(applySnapshot);
    else if (b.dataset.act === 'home') invoke('create_tab', { url: t.homepage, incognito: false }).then(applySnapshot);
    else if (b.dataset.act === 'launch') {
      try {
        const msg = await invoke('launch_ai_tool', { id: t.id });
        showToast(msg);
        setTimeout(aiRefresh, 2000);
      } catch (err) { showToast(String(err)); }
    } else if (b.dataset.act === 'install') {
      if (!b.dataset.armed) { b.dataset.armed = '1'; b.textContent = `Download from the official site and run the installer?`; return; }
      aiState.install[t.id] = 'Starting download…';
      renderAiTools();
      try { aiState.install[t.id] = await invoke('ai_install_tool', { id: t.id }); } catch (err) { aiState.install[t.id] = String(err); }
      renderAiTools();
    }
  }));
}

function renderAiModels() {
  const box = document.getElementById('ai-models');
  const sel = document.getElementById('ai-model');
  if (!box) return;
  const models = aiState.models;
  if (models === null) {
    box.innerHTML = `<p class="muted">Ollama isn't running. Install or launch it above to download and chat with models.</p>`;
  } else {
    box.innerHTML = `
      <div class="ai-model-list">${models.length ? models.map(m => `<span class="ai-chip">${escapeHtml(m.name)} <span class="muted">${fmtBytes(m.size)}</span></span>`).join('') : '<span class="muted">No Ollama models yet.</span>'}</div>
      <div class="row" style="gap:6px;flex-wrap:wrap;margin-top:8px;">
        ${AI_SUGGESTED_MODELS.map(m => `<button class="btn-ghost btn-sm ai-preset-btn" data-model="${escapeHtml(m.id)}">+ ${escapeHtml(m.label)}</button>`).join('')}
      </div>
      <div class="row" style="gap:6px;margin-top:6px;">
        <input id="ai-pull-name" type="text" list="ai-suggest" placeholder="e.g. llama3.2" style="flex:1;" />
        <datalist id="ai-suggest">${AI_SUGGESTED_MODELS.map(m => `<option value="${m.id}"></option>`).join('')}</datalist>
        <button id="ai-pull" class="btn-secondary btn-sm">${escapeHtml(tr('Download model'))}</button>
      </div>
      <div id="ai-pull-status" class="muted" style="font-size:12px;">${aiState.pulling ? escapeHtml(aiState.pulling) : 'Models come from the official Ollama library.'}</div>`;
    const pullModel = async (name) => {
      if (!name) return;
      aiState.pulling = `Downloading ${name}…`;
      renderAiModels();
      try { await invoke('ollama_pull', { model: name }); aiState.pulling = `${name} is ready.`; } catch (e) { aiState.pulling = String(e); }
      aiRefresh();
    };
    box.querySelector('#ai-pull').addEventListener('click', () => pullModel(box.querySelector('#ai-pull-name').value.trim()));
    box.querySelectorAll('.ai-preset-btn').forEach(btn => btn.addEventListener('click', () => pullModel(btn.dataset.model)));
  }
  if (sel) {
    const list = models || [];
    if (!aiState.model && list.length) aiState.model = list[0].name;
    sel.innerHTML = list.length ? list.map(m => `<option ${m.name === aiState.model ? 'selected' : ''}>${escapeHtml(m.name)}</option>`).join('') : '<option value="">No local model</option>';
    sel.onchange = () => { aiState.model = sel.value; };
  }
}

function renderAiLocalFiles() {
  const box = document.getElementById('ai-local-files');
  if (!box) return;
  const files = aiState.localFiles || [];
  if (!files.length) {
    box.innerHTML = '<div class="muted" style="font-size:12px;">Drop .gguf or .safetensors files into the models folder to list them here automatically.</div>';
    return;
  }
  box.innerHTML = '<div class="ai-model-list">' + files.map(f =>
    `<span class="ai-chip" title="${escapeHtml(f.rel_path)}"><strong>${escapeHtml(f.format)}</strong> ${escapeHtml(f.name)} <span class="muted">${fmtBytes(f.size_bytes)}</span></span>`
  ).join('') + '</div>';
}

function renderAiShortcuts() {
  const box = document.getElementById('ai-shortcuts');
  if (!box) return;
  const prefs = loadAiPrefs();
  box.innerHTML = `
    <div class="row" style="gap:6px;flex-wrap:wrap;margin-bottom:8px;">
      ${prefs.shortcuts.length ? prefs.shortcuts.map((sc, i) => `
        <span class="ai-chip">
          <button class="btn-ghost btn-sm" data-open="${i}">${escapeHtml(sc.name)}</button>
          <button class="btn-ghost btn-sm" data-del="${i}" title="Remove">✕</button>
        </span>`).join('') : '<span class="muted" style="font-size:12px;">Add local tool URLs (127.0.0.1 / localhost).</span>'}
    </div>
    <div class="row" style="gap:6px;flex-wrap:wrap;">
      <input id="ai-sc-name" type="text" placeholder="Name (e.g. ComfyUI)" style="width:160px;" />
      <input id="ai-sc-url" type="text" placeholder="http://127.0.0.1:8188" style="flex:1;min-width:180px;" />
      <button id="ai-sc-add" class="btn-secondary btn-sm">${escapeHtml(tr('Add'))}</button>
    </div>`;
  box.querySelectorAll('[data-open]').forEach(btn => btn.addEventListener('click', () => {
    const sc = loadAiPrefs().shortcuts[Number(btn.dataset.open)];
    if (sc && /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\])(:\d+)?(\/|$)/i.test(String(sc.url || ''))) invoke('create_tab', { url: sc.url, incognito: false }).then(applySnapshot);
  }));
  box.querySelectorAll('[data-del]').forEach(btn => btn.addEventListener('click', () => {
    const p = loadAiPrefs();
    p.shortcuts.splice(Number(btn.dataset.del), 1);
    saveAiPrefs(p);
    renderAiShortcuts();
  }));
  box.querySelector('#ai-sc-add').addEventListener('click', async () => {
    const name = box.querySelector('#ai-sc-name').value.trim();
    const url = box.querySelector('#ai-sc-url').value.trim();
    try {
      const [cleanName, cleanUrl] = await invoke('validate_ai_shortcut', { name, url });
      const p = loadAiPrefs();
      if (p.shortcuts.length >= 12) { showToast(tr('Maximum 12 custom shortcuts')); return; }
      p.shortcuts.push({ name: cleanName, url: cleanUrl });
      saveAiPrefs(p);
      renderAiShortcuts();
    } catch (err) { showToast(String(err)); }
  });
}

function renderAiLog() {
  const log = document.getElementById('ai-log');
  if (!log) return;
  log.innerHTML = aiState.chat.map(m => `<div class="ai-msg ${m.role}"><div class="ai-bubble"></div></div>`).join('') || '<p class="muted">Messages stay on this PC and are cleared when you close the browser.</p>';
  log.querySelectorAll('.ai-bubble').forEach((b, i) => { b.textContent = aiState.chat[i].content; });
  log.scrollTop = log.scrollHeight;
}

async function aiSend() {
  const inp = document.getElementById('ai-input');
  if (!inp || aiState.reqId) return;
  const text = inp.value.trim();
  if (!text) return;
  if (!aiState.model) { showToast(tr('Download a model first')); return; }
  inp.value = '';
  aiState.chat.push({ role: 'user', content: text });
  aiState.chat.push({ role: 'assistant', content: '' });
  if (aiState.chat.length > 60) aiState.chat.splice(0, aiState.chat.length - 60);
  renderAiLog();
  aiState.reqId = 'r' + Date.now();
  const history = aiState.chat.slice(0, -1).map(m => ({ role: m.role, content: m.content }));
  try { await invoke('ollama_chat', { requestId: aiState.reqId, model: aiState.model, messages: history }); } catch (e) {
    aiState.chat[aiState.chat.length - 1].content = String(e);
    aiState.reqId = '';
    renderAiLog();
  }
}

// ---------------------------------------------------------------------------
// Extensions panel & store-page shortcut (Windows)
// ---------------------------------------------------------------------------

function storeExtensionUrl(url) {
  if (!url) return false;
  return /^https:\/\/chromewebstore\.google\.com\/detail\//.test(url)
    || /^https:\/\/chrome\.google\.com\/webstore\/detail\//.test(url)
    || /^https:\/\/microsoftedge\.microsoft\.com\/addons\/detail\//.test(url)
    || /^https:\/\/addons\.opera\.com\/([a-z-]+\/)?extensions\/details\//.test(url);
}

async function installExtensionFromStore(input) {
  if (extBusy) return;
  extBusy = true;
  showToast(tr('Downloading extension…'));
  try {
    const r = await invoke('install_extension_from_store', { input });
    showToast(`${tr('Extension installed')}: ${r.name}`);
  } catch (e) { showToast(String(e)); }
  extBusy = false;
  if (openPanel === 'extensions') renderPanel();
}

async function renderExtensionsPanel(titleEl, body) {
  titleEl.textContent = tr('Extensions');
  try { extInfo = await invoke('list_extensions'); } catch (e) { extInfo = { supported: false, enabled: false, items: [] }; }
  if (!extInfo.supported) {
    body.innerHTML = `<p class="muted">Extensions are available in normal Windows windows (not in the Ghost Window or on Linux yet).</p>`;
    return;
  }
  const items = extInfo.items || [];
  body.innerHTML = `
    ${!extInfo.enabled ? `<div class="card"><strong>Extensions are turned off.</strong><button id="ext-turn-on" class="btn-primary btn-sm">${escapeHtml(tr('Enable extensions'))}</button></div>` : ''}
    <div class="card">
      <strong>Add from a store</strong>
      <div class="muted" style="font-size:12px;">Paste a Chrome Web Store, Microsoft Edge Add-ons or Opera add-ons link (or a Chrome extension ID).</div>
      <div class="row" style="gap:6px;"><input id="ext-url" type="text" placeholder="https://chromewebstore.google.com/detail/…" style="flex:1;min-width:0;" /><button id="ext-add" class="btn-primary btn-sm">${escapeHtml(tr('Add'))}</button></div>
      <div class="row" style="gap:6px;flex-wrap:wrap;">
        <button id="ext-store-chrome" class="btn-ghost btn-sm">Chrome Web Store ↗</button>
        <button id="ext-store-opera" class="btn-ghost btn-sm">Opera add-ons ↗</button>
        <button id="ext-store-edge" class="btn-ghost btn-sm">Edge Add-ons ↗</button>
      </div>
      <div class="row" style="gap:6px;flex-wrap:wrap;">
        <button id="ext-file" class="btn-secondary btn-sm">Install .crx / .zip…</button>
        <button id="ext-folder" class="btn-secondary btn-sm">Load unpacked folder…</button>
      </div>
      <div class="muted" style="font-size:11px;">Only install extensions you trust: they can read the pages they're allowed to access.</div>
    </div>
    <div id="ext-list" data-no-i18n>
      ${items.length === 0 ? '<p class="muted">No extensions installed.</p>' : items.map(x => `
        <div class="card ext-item" data-key="${escapeHtml(x.key)}">
          <div class="row-between"><strong>${escapeHtml(x.name)}</strong><input type="checkbox" class="ext-toggle" ${x.enabled ? 'checked' : ''} aria-label="Enable ${escapeHtml(x.name)}" /></div>
          <div class="muted" style="font-size:12px;">v${escapeHtml(x.version)} · ${escapeHtml(x.source)}${x.engine_id ? '' : ' · loads when a page opens'}</div>
          ${x.description ? `<div style="font-size:12px;">${escapeHtml(shortText(x.description, 160))}</div>` : ''}
          ${(x.permissions || []).length ? `<div class="muted" style="font-size:11px;">Permissions: ${escapeHtml((x.permissions || []).slice(0, 8).join(', '))}</div>` : ''}
          <div class="row" style="gap:6px;">
            ${x.popup ? '<button class="btn-secondary btn-sm" data-act="popup">Open</button>' : ''}
            ${x.options ? '<button class="btn-ghost btn-sm" data-act="options">Options</button>' : ''}
            <button class="btn-danger btn-sm" data-act="remove">${escapeHtml(tr('Remove'))}</button>
          </div>
        </div>`).join('')}
    </div>`;
  const on = (id, fn) => { const el = body.querySelector('#' + id); if (el) el.addEventListener('click', fn); };
  on('ext-turn-on', async () => { applySnapshot(await invoke('update_settings', { settings: { ...snapshot.settings, extensions_enabled: true } })); renderPanel(); });
  on('ext-add', () => { const v = body.querySelector('#ext-url').value.trim(); if (v) installExtensionFromStore(v); });
  on('ext-store-chrome', () => invoke('create_tab', { url: 'https://chromewebstore.google.com/', incognito: false }).then(applySnapshot));
  on('ext-store-opera', () => invoke('create_tab', { url: 'https://addons.opera.com/extensions/', incognito: false }).then(applySnapshot));
  on('ext-store-edge', () => invoke('create_tab', { url: 'https://microsoftedge.microsoft.com/addons/', incognito: false }).then(applySnapshot));
  on('ext-file', async () => {
    const p = await pickFile([{ name: 'Extension', extensions: ['crx', 'zip'] }]);
    if (p) try { const r = await invoke('install_extension_from_file', { path: p }); showToast(`${tr('Extension installed')}: ${r.name}`); renderPanel(); } catch (e) { showToast(String(e)); }
  });
  on('ext-folder', async () => {
    const p = await pickFile(undefined, true);
    if (p) try { const r = await invoke('install_extension_from_file', { path: p }); showToast(`${tr('Extension installed')}: ${r.name}`); renderPanel(); } catch (e) { showToast(String(e)); }
  });
  body.querySelectorAll('.ext-item').forEach(card => {
    const key = card.dataset.key;
    card.querySelector('.ext-toggle').addEventListener('change', async (e) => {
      await invoke('set_extension_enabled', { key, enabled: e.target.checked });
    });
    card.addEventListener('click', async (e) => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      if (b.dataset.act === 'remove') {
        if (!b.dataset.armed) { b.dataset.armed = '1'; b.textContent = 'Remove?'; return; }
        await invoke('remove_extension', { key });
        renderPanel();
      } else {
        try { const url = await invoke('extension_page_url', { key, page: b.dataset.act }); invoke('create_tab', { url, incognito: false }).then(applySnapshot); } catch (err) { showToast(String(err)); }
      }
    });
  });
}

// ---------------------------------------------------------------------------
// Translation (on-device first, online only with permission)
// ---------------------------------------------------------------------------

function openOnlineTranslation() {
  const t = activeTab();
  if (!t || !/^https?:/.test(t.url || '')) return;
  const tl = (snapshot.settings && snapshot.settings.translate_target_lang) || 'en';
  const trUrl = `https://translate.google.com/translate?sl=auto&tl=${encodeURIComponent(tl)}&u=${encodeURIComponent(t.url)}`;
  invoke('create_tab', { url: trUrl, incognito: t.incognito }).then(applySnapshot);
}

function translateActivePageSmart() {
  const t = activeTab();
  if (!t || !t.url || !t.url.startsWith('http')) { showToast(tr('Open a webpage first to translate')); return; }
  const tl = (snapshot.settings && snapshot.settings.translate_target_lang) || 'en';
  invoke('translate_page', { target: tl }).catch(() => offerOnlineTranslation('On-device translation is unavailable.'));
}

function offerOnlineTranslation(reason) {
  const t = activeTab();
  if (t && t.incognito) { showToast(reason); return; }
  if (snapshot.settings.translate_online_enabled) { openOnlineTranslation(); return; }
  showActionToast(`${reason} Send this page's address to Google Translate?`, [
    { label: 'Use online translation', run: openOnlineTranslation },
  ]);
}

function handleTranslateStatus(p) {
  if (!p) return;
  const t = activeTab();
  if (t && p.tab_id && p.tab_id !== t.id) return;
  switch (p.status) {
    case 'translating': showToast(tr('Translating page…')); break;
    case 'downloading': showToast('Downloading the translation model…'); break;
    case 'needs-download': showToast('Click “Download translation” on the page to get the language model (one time).'); break;
    case 'same-language': showToast('This page is already in your language.'); break;
    case 'done': showActionToast('Page translated', [{ label: 'Show original', run: () => invoke('restore_translation') }]); break;
    case 'unavailable': offerOnlineTranslation('This language pair isn\'t available on this device.'); break;
    case 'error': offerOnlineTranslation('Translation failed.'); break;
    default: break;
  }
}

// ---------------------------------------------------------------------------
// Page right-click actions from the native web context menu
// ---------------------------------------------------------------------------

function handlePageContextAction(p) {
  if (!p) return;
  const payload = String(p.payload || '');
  // New tabs inherit the source tab's privacy: a private tab never opens a normal one
  const src = (snapshot.tabs || []).find(t => t.id === p.tab_id) || activeTab();
  const privateSrc = Boolean(src && src.incognito);
  if (p.action === 'open_bg') {
    if (/^https?:\/\//.test(payload)) invoke('open_tab_background', { url: payload, incognito: privateSrc }).then(applySnapshot).then(() => showToast(tr('Opened in background'))).catch(e => showToast(String(e)));
  } else if (p.action === 'open_private') {
    if (/^https?:\/\//.test(payload)) invoke('create_tab', { url: payload, incognito: true }).then(applySnapshot);
  } else if (p.action === 'search' || p.action === 'search_selection') {
    const q = payload.trim().slice(0, 500);
    if (q) invoke('create_tab', { url: q, incognito: privateSrc }).then(applySnapshot);
  } else if (p.action === 'translate') {
    translateActivePageSmart();
  }
}

// ---------------------------------------------------------------------------
// Tab dragging: reorder in the strip; drag out to tear off (Windows)
// ---------------------------------------------------------------------------

function attachTabDrag(div, t, isVertical) {
  if (t && (t.url === 'moon://gaming' || t.url === 'moon://ai' || t.url === 'moon://movies')) return;
  div.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.target.closest('.tab-close') || e.target.closest('.tab-audio-btn')) return;
    const container = div.parentElement;
    if (!container) return;
    const startX = e.clientX;
    const startY = e.clientY;
    let dragging = false;
    let targetIndex = -1;
    const pid = e.pointerId;
    const siblings = () => Array.from(container.querySelectorAll(isVertical ? '.vtab-item' : '.tab-item'));
    const tearDist = 56;

    const move = (ev) => {
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      if (!dragging) {
        if (Math.abs(dx) < 6 && Math.abs(dy) < 6) return;
        dragging = true;
        tabDragActive = true;
        try { div.setPointerCapture(pid); } catch (_) {}
        div.classList.add('tab-dragging');
        document.body.classList.add('tab-drag-on');
      }
      const along = isVertical ? dy : dx;
      const across = isVertical ? dx : dy;
      const out = Math.abs(across) > tearDist || ev.clientY < -10 || ev.clientX < -10 || ev.clientX > window.innerWidth + 10;
      div.classList.toggle('tab-tearing', out && featIsWindows() && !snapshot.is_ghost_window);
      div.style.transform = isVertical ? `translateY(${along}px)` : `translateX(${along}px)`;
      const items = siblings();
      const pos = isVertical ? ev.clientY : ev.clientX;
      const lockedHubCount = items.filter(it => it.classList.contains('hub-tab')).length;
      targetIndex = items.length;
      for (let i = lockedHubCount; i < items.length; i++) {
        const r = items[i].getBoundingClientRect();
        const mid = isVertical ? r.top + r.height / 2 : r.left + r.width / 2;
        if (pos < mid) { targetIndex = i; break; }
      }
      if (targetIndex < lockedHubCount) targetIndex = lockedHubCount;
      items.forEach((it, i) => it.classList.toggle('tab-drop-before', i === targetIndex && it !== div && !out));
    };

    const finish = async (ev, cancelled) => {
      div.removeEventListener('pointermove', move);
      div.removeEventListener('pointerup', up);
      div.removeEventListener('pointercancel', cancel);
      if (!dragging) return;
      const tearing = div.classList.contains('tab-tearing');
      siblings().forEach(it => it.classList.remove('tab-drop-before'));
      div.classList.remove('tab-dragging', 'tab-tearing');
      div.style.transform = '';
      document.body.classList.remove('tab-drag-on');
      // swallow the click that follows a drag
      const swallow = (ce) => { ce.stopPropagation(); ce.preventDefault(); };
      div.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => div.removeEventListener('click', swallow, { capture: true }), 50);
      tabDragActive = false;
      if (cancelled) { renderChrome(); return; }
      try {
        if (tearing) {
          applySnapshot(await invoke('detach_tab', { tabId: t.id, screenX: ev.screenX, screenY: ev.screenY }));
        } else if (targetIndex >= 0) {
          // map DOM index (visible tabs) to the tab list index
          const items = siblings();
          const beforeEl = items[targetIndex];
          const ids = snapshot.tabs.map(x => x.id);
          let to = ids.length;
          if (beforeEl && beforeEl !== div && beforeEl.dataset.tabId) to = ids.indexOf(beforeEl.dataset.tabId);
          else if (beforeEl === div) to = ids.indexOf(t.id);
          const from = ids.indexOf(t.id);
          if (from >= 0 && to >= 0) {
            if (to > from) to -= 1;
            if (to !== from) applySnapshot(await invoke('move_tab', { tabId: t.id, toIndex: to }));
            else renderChrome();
          }
        }
      } catch (err) { showToast(String(err)); renderChrome(); }
    };
    const up = (ev) => finish(ev, false);
    const cancel = (ev) => finish(ev, true);
    div.addEventListener('pointermove', move);
    div.addEventListener('pointerup', up);
    div.addEventListener('pointercancel', cancel);
  });
}

// ---------------------------------------------------------------------------
// Onboarding: use-case step (Everyday / Gaming / AI & Tech) + performance mode
// ---------------------------------------------------------------------------

function renderUseCaseStep(ov, dots, totalSteps) {
  ov.innerHTML = `
    <div class="onboard-card">
      <div class="onboard-steps"><div class="onboard-dots">${dots}</div><span class="muted">Step 3 of ${totalSteps}</span></div>
      <div class="onboard-hero"><div class="onboard-crest">🧭</div><div>
        <h2>${escapeHtml(tr('Optional Mods (off by default)'))}</h2>
        <p>${escapeHtml(tr(onboardingUse.answeredByInstaller ? 'Your optional mod choices from the installer were applied. You can change them anytime in Settings → Mods.' : 'Both are off by default. You can turn them on or off anytime in Settings → Mods.'))}</p></div></div>
      ${onboardingUse.answeredByInstaller ? '' : `<div class="usecase-grid">
        <button class="usecase-card active" data-use="everyday" disabled><div class="uc-ico">🌙</div><strong>${escapeHtml(tr('Everyday browsing'))}</strong><span>Private, fast and ad-free. Always on.</span></button>
        <button class="usecase-card ${onboardingUse.gaming ? 'active' : ''}" data-use="gaming"><div class="uc-ico">🎮</div><strong>${escapeHtml(tr('Gaming Hub — Free games & deals'))}</strong><span>Pins a Gaming Hub tab with free games and deals.</span></button>
        <button class="usecase-card ${onboardingUse.ai ? 'active' : ''}" data-use="ai"><div class="uc-ico">🤖</div><strong>${escapeHtml(tr('AI Hub — Local AI tools & models'))}</strong><span>Pins an AI Hub tab for local AI tools and models.</span></button>
      </div>`}
      ${onboardingUse.ai && featIsWindows() ? `
        <label class="switch-row card"><span>Download and install Ollama now (official installer from ollama.com, about 1 GB)</span>
          <input id="ob-install-ollama" type="checkbox" ${onboardingUse.installOllama ? 'checked' : ''} /></label>` : ''}
      <div class="card">
        <strong>${escapeHtml(tr('Performance Mode'))}</strong>
        <div class="seg-row">
          <button class="seg-btn ${!onboardingUse.lite ? 'active' : ''}" data-lite="0">${escapeHtml(tr('Custom — your own settings'))}</button>
          <button class="seg-btn ${onboardingUse.lite ? 'active' : ''}" data-lite="1">${escapeHtml(tr('Lite — lowest RAM & CPU'))}</button>
        </div>
      </div>
      <div class="onboard-footer">
        <button id="ob-back-uc" class="btn-ghost btn-sm">${escapeHtml(tr('← Back'))}</button>
        <button id="ob-next-uc" class="btn-primary">${escapeHtml(tr('Continue →'))}</button>
      </div>
    </div>`;
  ov.querySelectorAll('.usecase-card[data-use="gaming"], .usecase-card[data-use="ai"]').forEach(c => c.addEventListener('click', () => {
    onboardingUse[c.dataset.use] = !onboardingUse[c.dataset.use];
    if (!onboardingUse.ai) onboardingUse.installOllama = false;
    renderOnboarding();
  }));
  const oll = ov.querySelector('#ob-install-ollama');
  if (oll) oll.addEventListener('change', () => { onboardingUse.installOllama = oll.checked; });
  ov.querySelectorAll('.seg-btn[data-lite]').forEach(b => b.addEventListener('click', () => { onboardingUse.lite = b.dataset.lite === '1'; renderOnboarding(); }));
  ov.querySelector('#ob-back-uc').addEventListener('click', () => { onboardingStep = 2; renderOnboarding(); ensureOnboardingSourcesLoaded(); });
  ov.querySelector('#ob-next-uc').addEventListener('click', () => { onboardingStep = 4; renderOnboarding(); });
}

async function applyOnboardingChoices() {
  try { await invoke('mark_whats_new_seen'); } catch (_) {}
  whatsNewChecked = true;
  try {
    if (onboardingUse.lite) await setPerfMode('lite');
    if (onboardingUse.gaming) applySnapshot(await invoke('set_mod_enabled', { name: 'gaming', enabled: true }));
    if (onboardingUse.ai) applySnapshot(await invoke('set_mod_enabled', { name: 'ai', enabled: true }));
    if (onboardingUse.installOllama) {
      showToast('Downloading the Ollama installer…');
      invoke('ai_install_tool', { id: 'ollama' }).then(m => showToast(m)).catch(e => showToast(String(e)));
    }
  } catch (e) { showToast(String(e)); }
}

// ---------------------------------------------------------------------------
// Per-render hooks & events
// ---------------------------------------------------------------------------

function featureAfterRender() {
  applyI18n();
  // Store-page chip: "Add to MoonBrowser"
  const chip = document.getElementById('btn-add-ext');
  if (chip) {
    const t = activeTab();
    const show = Boolean(t && storeExtensionUrl(t.url) && featIsWindows() && !snapshot.is_ghost_window && !t.incognito);
    chip.classList.toggle('hidden', !show);
  }
  // What's New: open once after each update (never on first install, in Ghost or detached windows)
  const _wnLang = (snapshot && snapshot.settings && snapshot.settings.ui_language) || 'en';
  const _wnI18nReady = _wnLang === 'en' || !isUiLang(_wnLang) || Boolean(I18N_DICTS[_wnLang]);
  if (!whatsNewChecked && _wnI18nReady && snapshot && !snapshot.is_ghost_window && !snapshot.is_satellite && !snapshot.show_onboarding && snapshot.settings.onboarding_completed) {
    whatsNewChecked = true;
    if (snapshot.settings.last_seen_version !== snapshot.app_version) {
      invoke('mark_whats_new_seen').catch(() => {});
      const toast = () => showActionToast(tr('MoonBrowser was updated to v{v}.').replace('{v}', snapshot.app_version), [{ label: tr("What's New"), run: () => openInternalPage('moon://whatsnew') }], 12000);
      // Reuse a What's New tab that is already open instead of adding another
      if ((snapshot.tabs || []).some(t => t.url === 'moon://whatsnew')) { toast(); return; }
      invoke('open_tab_background', { url: 'moon://whatsnew', incognito: false }).then(applySnapshot).then(() => {
        showActionToast(tr('MoonBrowser was updated to v{v}.').replace('{v}', snapshot.app_version), [{ label: tr("What's New"), run: () => openInternalPage('moon://whatsnew') }], 12000);
      }).catch(() => {});
    }
  }
}

async function bindFeatureEvents() {
  const chip = document.getElementById('btn-add-ext');
  if (chip) chip.addEventListener('click', () => { const t = activeTab(); if (t) installExtensionFromStore(t.url); });
  await listen('page-context-action', (ev) => handlePageContextAction(ev.payload));
  await listen('translate-status', (ev) => handleTranslateStatus(ev.payload));
  await listen('extensions-changed', () => { if (openPanel === 'extensions') renderPanel(); });
  await listen('extensions-error', (ev) => showToast(String(ev.payload || 'Extension error')));
  await listen('ntp-background-changed', () => { ntpBgLoaded = false; ntpBgData = null; if (snapshot) renderNtp(); });
  await listen('ai-install-progress', (ev) => {
    const p = ev.payload || {};
    aiState.install[p.id] = p.done ? 'Download finished. Follow the installer window, then press Refresh.' : (p.total ? `Downloading… ${Math.round(p.received / p.total * 100)}%` : `Downloading… ${fmtBytes(p.received || 0)}`);
    renderAiTools();
  });
  await listen('ai-pull-progress', (ev) => {
    const p = ev.payload || {};
    aiState.pulling = `${p.model}: ${p.status}${p.total ? ` ${Math.round(p.completed / p.total * 100)}%` : ''}`;
    const st = document.getElementById('ai-pull-status');
    if (st) st.textContent = aiState.pulling;
  });
  await listen('ai-chat-chunk', (ev) => {
    const p = ev.payload || {};
    if (p.id !== aiState.reqId) return;
    const last = aiState.chat[aiState.chat.length - 1];
    if (last && last.role === 'assistant') last.content += p.text || '';
    if (p.done) aiState.reqId = '';
    const log = document.getElementById('ai-log');
    const bubbles = log ? log.querySelectorAll('.ai-bubble') : [];
    if (bubbles.length === aiState.chat.length && last) { bubbles[bubbles.length - 1].textContent = last.content; log.scrollTop = log.scrollHeight; }
    else renderAiLog();
  });
}


// ---------------------------------------------------------------------------
// Dedicated Full-Page Bookmark Manager (moon://bookmarks)
// ---------------------------------------------------------------------------
const bmFullState = {
  view: 'all',
  folder: null,
  query: '',
  sort: 'most_used',
  threshold: 5,
  checkedIds: new Set(),
  checkedInitForThreshold: null,
  editingId: null,
  adding: false,
  items: [],
};

function bmFormatPct(pct) {
  const n = Number(pct) || 0;
  if (n <= 0) return '0%';
  if (n < 1) return n.toFixed(1) + '%';
  return (Math.round(n * 10) % 10 === 0 ? Math.round(n) : n.toFixed(1)) + '%';
}

function bmPctClass(pct) {
  const n = Number(pct) || 0;
  if (n >= 15) return 'bm-pct high';
  if (n > 0) return 'bm-pct mid';
  return 'bm-pct zero';
}

function bmInitCleanupSelection(items, threshold) {
  bmFullState.checkedIds = new Set();
  for (const b of items) {
    const pct = Number(b.usage_pct) || 0;
    const match = threshold === 0 ? pct === 0 : pct < threshold;
    if (match) bmFullState.checkedIds.add(b.id);
  }
  bmFullState.checkedInitForThreshold = threshold;
}

async function renderFullBookmarkManager(view, opts = {}) {
  if (!view) return;
  if (!opts.skipFetch) {
    try {
      bmFullState.items = await invoke('get_bookmarks_with_usage');
    } catch (_) {
      bmFullState.items = (snapshot.bookmarks || []).map(b => ({ ...b, visit_count: 0, usage_pct: 0 }));
    }
    if (bmFullState.view === 'cleanup' && bmFullState.checkedInitForThreshold !== bmFullState.threshold) {
      bmInitCleanupSelection(bmFullState.items, bmFullState.threshold);
    }
  }

  const allItems = bmFullState.items || [];
  const root = bmTree(allItems);
  const folders = bmFolderPaths(root);
  const q = bmFullState.query.trim().toLowerCase();

  let filtered = allItems.filter(b => {
    if (q) {
      return (b.title || '').toLowerCase().includes(q)
        || (b.url || '').toLowerCase().includes(q)
        || (b.folder || '').toLowerCase().includes(q);
    }
    if (bmFullState.view === 'cleanup') return true;
    if (bmFullState.folder === null) return true;
    return (b.folder || '') === bmFullState.folder;
  });

  if (bmFullState.view === 'cleanup') {
    filtered = [...filtered].sort((a, b) =>
      (a.usage_pct - b.usage_pct)
      || (a.visit_count - b.visit_count)
      || (a.title || '').localeCompare(b.title || '')
    );
  } else {
    filtered = [...filtered].sort((a, b) => {
      if (bmFullState.sort === 'most_used') return (b.usage_pct - a.usage_pct) || (b.visit_count - a.visit_count) || (a.title || '').localeCompare(b.title || '');
      if (bmFullState.sort === 'least_used') return (a.usage_pct - b.usage_pct) || (a.visit_count - b.visit_count) || (a.title || '').localeCompare(b.title || '');
      if (bmFullState.sort === 'name') return (a.title || a.url || '').localeCompare(b.title || b.url || '');
      if (bmFullState.sort === 'newest') return (b.created_at || 0) - (a.created_at || 0);
      return 0;
    });
  }

  const unusedCount = allItems.filter(b => (Number(b.usage_pct) || 0) === 0).length;
  const editing = bmFullState.editingId ? allItems.find(b => b.id === bmFullState.editingId) : null;
  const selectedCount = [...bmFullState.checkedIds].filter(id => allItems.some(b => b.id === id)).length;

  view.innerHTML = `
    <div class="hub-wrap wide bmf-wrap" data-no-i18n>
      <div class="bmf-header">
        <div class="hub-head">
          <div class="hub-crest" style="font-size:24px;">★</div>
          <div>
            <h1>${escapeHtml(tr('Bookmark Manager'))}</h1>
            <p class="muted">${escapeHtml(tr('Drag to organize, view local visit usage, and clean up unused bookmarks.'))}</p>
          </div>
        </div>
        <div class="bmf-head-actions">
          <button id="bmf-auto-org" class="btn-primary btn-sm">✨ ${escapeHtml(tr('Auto-Organize'))}</button>
          <button id="bmf-add-btn" class="btn-secondary btn-sm">+ ${escapeHtml(tr('Add Bookmark'))}</button>
          <button id="bmf-import" class="btn-secondary btn-sm">${escapeHtml(tr('Import'))}</button>
          <button id="bmf-export-html" class="btn-ghost btn-sm">${escapeHtml(tr('Export HTML'))}</button>
          <button id="bmf-export-json" class="btn-ghost btn-sm">${escapeHtml(tr('Export JSON'))}</button>
        </div>
      </div>

      <div class="bmf-toolbar">
        <div class="bmf-tabs">
          <button id="bmf-tab-all" class="bmf-tab ${bmFullState.view === 'all' ? 'active' : ''}">${escapeHtml(tr('All bookmarks'))} <span class="bmf-pill">${allItems.length}</span></button>
          <button id="bmf-tab-cleanup" class="bmf-tab ${bmFullState.view === 'cleanup' ? 'active' : ''}">🧹 ${escapeHtml(tr('Clean Unused Bookmarks'))} <span class="bmf-pill">${unusedCount}</span></button>
        </div>
        <div class="bmf-controls">
          <input id="bmf-search" type="search" value="${escapeHtml(bmFullState.query)}" placeholder="${escapeHtml(tr('Search bookmarks...'))}" />
          ${bmFullState.view === 'all' ? `
            <select id="bmf-sort" aria-label="${escapeHtml(tr('Sort by'))}">
              <option value="most_used" ${bmFullState.sort === 'most_used' ? 'selected' : ''}>${escapeHtml(tr('Most Used'))}</option>
              <option value="least_used" ${bmFullState.sort === 'least_used' ? 'selected' : ''}>${escapeHtml(tr('Least Used'))}</option>
              <option value="name" ${bmFullState.sort === 'name' ? 'selected' : ''}>${escapeHtml(tr('Name'))}</option>
              <option value="newest" ${bmFullState.sort === 'newest' ? 'selected' : ''}>${escapeHtml(tr('Newest'))}</option>
            </select>
          ` : ''}
        </div>
      </div>

      ${bmFullState.adding || editing ? `
        <div class="card bmf-editor">
          <strong>${escapeHtml(editing ? tr('Edit Bookmark') : tr('Add Bookmark'))}</strong>
          <div class="bmf-editor-grid">
            <div>
              <label class="field-label">${escapeHtml(tr('Title'))}</label>
              <input id="bmf-ed-title" type="text" value="${escapeHtml(editing ? editing.title : '')}" placeholder="${escapeHtml(tr('Site title'))}" />
            </div>
            <div>
              <label class="field-label">${escapeHtml(tr('Address'))}</label>
              <input id="bmf-ed-url" type="text" value="${escapeHtml(editing ? editing.url : 'https://')}" placeholder="https://example.com" />
            </div>
            <div>
              <label class="field-label">${escapeHtml(tr('Folder'))}</label>
              <input id="bmf-ed-folder" type="text" list="bmf-folder-list" value="${escapeHtml(editing ? (editing.folder || '') : (bmFullState.folder || ''))}" placeholder="${escapeHtml(tr('Unsorted'))}" />
              <datalist id="bmf-folder-list">${folders.map(p => `<option value="${escapeHtml(p)}"></option>`).join('')}</datalist>
            </div>
          </div>
          <div class="row" style="gap:8px;margin-top:8px;">
            <button id="bmf-ed-save" class="btn-primary btn-sm">${escapeHtml(tr('Save'))}</button>
            <button id="bmf-ed-cancel" class="btn-ghost btn-sm">${escapeHtml(tr('Cancel'))}</button>
          </div>
        </div>
      ` : ''}

      <div class="bmf-layout">
        <aside class="bmf-sidebar card">
          <div class="bmf-side-title">${escapeHtml(tr('Folders'))}</div>
          <div class="bm-folders" id="bmf-folders">
            <button class="bm-folder-row ${bmFullState.folder === null && bmFullState.view === 'all' ? 'active' : ''}" data-path="__all">📚 ${escapeHtml(tr('All bookmarks'))} <span class="muted">${allItems.length}</span></button>
            <button class="bm-folder-row ${bmFullState.folder === '' && bmFullState.view === 'all' ? 'active' : ''}" data-path="">📄 ${escapeHtml(tr('Unsorted'))} <span class="muted">${root.items.length}</span></button>
            ${folders.map(p => {
              const depth = p.split('/').length - 1;
              const node = bmFindFolder(root, p);
              return `<button class="bm-folder-row ${bmFullState.folder === p && bmFullState.view === 'all' ? 'active' : ''}" data-path="${escapeHtml(p)}" style="padding-left:${10 + depth * 14}px;">📁 ${escapeHtml(p.split('/').pop().trim())} <span class="muted">${bmCount(node)}</span></button>`;
            }).join('')}
          </div>
          <div class="muted" style="font-size:11px;margin-top:10px;line-height:1.45;">
            ${escapeHtml(tr('Usage % is calculated 100% locally from your browsing history.'))}
          </div>
        </aside>

        <section class="bmf-main card">
          ${bmFullState.view === 'cleanup' ? `
            <div class="bmf-cleanup-bar">
              <div class="bmf-cleanup-left">
                <span class="muted" style="font-size:12px;">${escapeHtml(tr('Pre-select bookmarks below:'))}</span>
                <div class="bmf-thresh-group">
                  ${[0, 1, 5, 10].map(t => `<button class="bmf-thresh-btn ${bmFullState.threshold === t ? 'active' : ''}" data-thresh="${t}">${t === 0 ? '0%' : '&lt; ' + t + '%'}</button>`).join('')}
                </div>
                <button id="bmf-sel-all" class="btn-ghost btn-sm">${escapeHtml(tr('Select All'))}</button>
                <button id="bmf-sel-none" class="btn-ghost btn-sm">${escapeHtml(tr('Unselect All'))}</button>
              </div>
              <button id="bmf-del-selected" class="btn-danger btn-sm" ${selectedCount === 0 ? 'disabled' : ''}>🗑 ${escapeHtml(tr('Delete Selected ({n})').replace('{n}', String(selectedCount)))}</button>
            </div>
            <p class="muted" style="font-size:12px;margin:0 0 10px;">${escapeHtml(tr('Uncheck any bookmark you want to keep, then click Delete Selected to clean up clutter.'))}</p>
          ` : `
            <div class="bmf-list-hint muted">${escapeHtml(tr('Drag ⋮⋮ to reorder or drop onto a folder.'))}</div>
          `}

          <div id="bmf-list" class="bmf-list">
            ${filtered.length === 0 ? `<p class="muted" style="padding:18px 4px;">${escapeHtml(tr('No bookmarks here yet.'))}</p>` : filtered.map(b => {
              const letter = ((b.title || b.url || '?').replace(/^https?:\/\/(www\.)?/i, '').charAt(0) || '?').toUpperCase();
              const isChecked = bmFullState.checkedIds.has(b.id);
              const visitTip = tr('{n} local visits').replace('{n}', String(b.visit_count || 0));
              return `
                <div class="bmf-row ${bmFullState.view === 'cleanup' && isChecked ? 'is-checked' : ''}" data-id="${escapeHtml(b.id)}">
                  ${bmFullState.view === 'cleanup'
                    ? `<label class="bmf-check-wrap"><input type="checkbox" class="bmf-chk" data-id="${escapeHtml(b.id)}" ${isChecked ? 'checked' : ''} /></label>`
                    : `<span class="bm-handle bmf-handle" title="Drag">⋮⋮</span>`}
                  <div class="bmf-fav" data-fav-url="${escapeHtml(b.url)}"><span class="fav-fallback">${escapeHtml(letter)}</span></div>
                  <div class="bmf-info" data-act="open">
                    <div class="bmf-title">${escapeHtml(b.title || b.url)}</div>
                    <div class="bmf-url">${escapeHtml(b.url)}</div>
                  </div>
                  ${b.folder ? `<span class="bmf-folder-pill">📁 ${escapeHtml(b.folder)}</span>` : ''}
                  <span class="${bmPctClass(b.usage_pct)}" title="${escapeHtml(visitTip)}">${escapeHtml(bmFormatPct(b.usage_pct))}</span>
                  <div class="bmf-row-actions">
                    <button class="mini-btn" data-act="newtab" title="${escapeHtml(tr('Open in new tab'))}">↗</button>
                    <button class="mini-btn" data-act="edit" title="${escapeHtml(tr('Edit'))}">✎</button>
                    <button class="mini-btn" data-act="del" title="${escapeHtml(tr('Delete'))}">✕</button>
                  </div>
                </div>
              `;
            }).join('')}
          </div>
        </section>
      </div>
    </div>
  `;

  view.querySelectorAll('.bmf-fav[data-fav-url]').forEach(el => moonLoadFavicon(el.dataset.favUrl, el));

  const syncAfterMutation = async (nextBms) => {
    if (Array.isArray(nextBms)) snapshot.bookmarks = nextBms;
    bmBarKey = '';
    renderChrome();
    await renderFullBookmarkManager(view);
  };

  view.querySelector('#bmf-tab-all').addEventListener('click', () => {
    bmFullState.view = 'all';
    renderFullBookmarkManager(view, { skipFetch: true });
  });
  view.querySelector('#bmf-tab-cleanup').addEventListener('click', () => {
    bmFullState.view = 'cleanup';
    if (bmFullState.checkedInitForThreshold !== bmFullState.threshold) {
      bmInitCleanupSelection(bmFullState.items, bmFullState.threshold);
    }
    renderFullBookmarkManager(view, { skipFetch: true });
  });

  const searchEl = view.querySelector('#bmf-search');
  searchEl.addEventListener('input', () => {
    bmFullState.query = searchEl.value;
    const pos = searchEl.selectionStart;
    renderFullBookmarkManager(view, { skipFetch: true }).then(() => {
      const s2 = view.querySelector('#bmf-search');
      if (s2) { s2.focus(); try { s2.setSelectionRange(pos, pos); } catch (_) {} }
    });
  });
  const sortEl = view.querySelector('#bmf-sort');
  if (sortEl) {
    sortEl.addEventListener('change', () => {
      bmFullState.sort = sortEl.value;
      renderFullBookmarkManager(view, { skipFetch: true });
    });
  }

  view.querySelectorAll('#bmf-folders .bm-folder-row').forEach(btn => {
    btn.addEventListener('click', () => {
      bmFullState.view = 'all';
      bmFullState.folder = btn.dataset.path === '__all' ? null : btn.dataset.path;
      bmFullState.query = '';
      renderFullBookmarkManager(view, { skipFetch: true });
    });
  });

  view.querySelector('#bmf-auto-org').addEventListener('click', async () => {
    try {
      const res = await invoke('auto_organize_bookmarks');
      showToast(
        tr('Auto-organized: {d} duplicate(s) merged, {o} bookmark(s) sorted into folders.')
          .replace('{d}', String(res.duplicates_removed))
          .replace('{o}', String(res.organized_count))
      );
      await syncAfterMutation(res.bookmarks);
    } catch (e) { showToast(String(e)); }
  });

  view.querySelector('#bmf-add-btn').addEventListener('click', () => {
    bmFullState.editingId = null;
    bmFullState.adding = !bmFullState.adding;
    renderFullBookmarkManager(view, { skipFetch: true });
  });
  if (bmFullState.adding || editing) {
    view.querySelector('#bmf-ed-save').addEventListener('click', async () => {
      const title = view.querySelector('#bmf-ed-title').value;
      const url = view.querySelector('#bmf-ed-url').value;
      const folder = view.querySelector('#bmf-ed-folder').value;
      try {
        const next = editing
          ? await invoke('update_bookmark', { id: editing.id, title, url, folder })
          : await invoke('add_bookmark_to_folder', { title, url, folder });
        bmFullState.editingId = null;
        bmFullState.adding = false;
        await syncAfterMutation(next);
      } catch (e) { showToast(String(e)); }
    });
    view.querySelector('#bmf-ed-cancel').addEventListener('click', () => {
      bmFullState.editingId = null;
      bmFullState.adding = false;
      renderFullBookmarkManager(view, { skipFetch: true });
    });
  }

  view.querySelector('#bmf-import').addEventListener('click', async () => {
    const path = await pickFile([{ name: 'Bookmarks', extensions: ['html', 'htm', 'json'] }]);
    if (!path) return;
    try {
      const r = await invoke('import_bookmarks_file', { path });
      const msg = r.speed_dial_added > 0
        ? tr('Imported {n} bookmarks ({s} added to Speed Dial)').replace('{n}', String(r.imported)).replace('{s}', String(r.speed_dial_added))
        : tr('Imported {n} bookmarks ({d} duplicates skipped)').replace('{n}', String(r.imported)).replace('{d}', String(r.skipped_duplicates));
      showToast(msg);
      await refreshSnapshot();
      bmBarKey = '';
      await renderFullBookmarkManager(view);
    } catch (e) { showToast(String(e)); }
  });
  const doExp = async (format) => {
    const path = await pickSavePath(
      format === 'json' ? 'moonbrowser-bookmarks.json' : 'moonbrowser-bookmarks.html',
      [{ name: format.toUpperCase(), extensions: [format] }]
    );
    if (!path) return;
    try {
      const n = await invoke('export_bookmarks', { path, format });
      showToast(`${tr('Bookmarks exported')} (${n})`);
    } catch (e) { showToast(String(e)); }
  };
  view.querySelector('#bmf-export-html').addEventListener('click', () => doExp('html'));
  view.querySelector('#bmf-export-json').addEventListener('click', () => doExp('json'));

  if (bmFullState.view === 'cleanup') {
    view.querySelectorAll('.bmf-thresh-btn').forEach(btn => {
      btn.addEventListener('click', () => {
        const t = Number(btn.dataset.thresh);
        bmFullState.threshold = t;
        bmInitCleanupSelection(bmFullState.items, t);
        renderFullBookmarkManager(view, { skipFetch: true });
      });
    });
    view.querySelector('#bmf-sel-all').addEventListener('click', () => {
      filtered.forEach(b => bmFullState.checkedIds.add(b.id));
      renderFullBookmarkManager(view, { skipFetch: true });
    });
    view.querySelector('#bmf-sel-none').addEventListener('click', () => {
      bmFullState.checkedIds.clear();
      renderFullBookmarkManager(view, { skipFetch: true });
    });
    view.querySelectorAll('.bmf-chk').forEach(chk => {
      chk.addEventListener('change', () => {
        if (chk.checked) bmFullState.checkedIds.add(chk.dataset.id);
        else bmFullState.checkedIds.delete(chk.dataset.id);
        renderFullBookmarkManager(view, { skipFetch: true });
      });
    });
    view.querySelector('#bmf-del-selected').addEventListener('click', async () => {
      const ids = [...bmFullState.checkedIds].filter(id => allItems.some(b => b.id === id));
      if (!ids.length) return;
      try {
        const next = await invoke('batch_delete_bookmarks', { ids });
        bmFullState.checkedIds.clear();
        bmFullState.checkedInitForThreshold = null;
        showToast(tr('Deleted {n} unused bookmark(s).').replace('{n}', String(ids.length)));
        await syncAfterMutation(next);
      } catch (e) { showToast(String(e)); }
    });
  }

  const listEl = view.querySelector('#bmf-list');
  listEl.addEventListener('click', async (e) => {
    const row = e.target.closest('.bmf-row');
    if (!row) return;
    const b = allItems.find(x => x.id === row.dataset.id);
    if (!b) return;
    const actEl = e.target.closest('[data-act]');
    const act = actEl ? actEl.dataset.act : '';
    if (act === 'open') bmOpen(b, 'new');
    else if (act === 'newtab') bmOpen(b, 'bg');
    else if (act === 'edit') {
      bmFullState.adding = false;
      bmFullState.editingId = b.id;
      renderFullBookmarkManager(view, { skipFetch: true });
    } else if (act === 'del') {
      const next = await invoke('delete_bookmark', { id: b.id });
      bmFullState.checkedIds.delete(b.id);
      await syncAfterMutation(next);
    }
  });

  listEl.querySelectorAll('.bmf-handle').forEach(h => h.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const row = h.closest('.bmf-row');
    const id = row.dataset.id;
    row.classList.add('dragging');
    h.setPointerCapture(e.pointerId);
    let target = null;
    const clear = () => view.querySelectorAll('.drop-before,.drop-into').forEach(x => x.classList.remove('drop-before', 'drop-into'));
    const move = (ev) => {
      clear();
      const el = document.elementFromPoint(ev.clientX, ev.clientY);
      const r2 = el && el.closest('.bmf-row');
      const f2 = el && el.closest('.bm-folder-row');
      if (r2 && r2.dataset.id !== id) { r2.classList.add('drop-before'); target = { row: r2.dataset.id }; }
      else if (f2 && f2.dataset.path !== '__all') { f2.classList.add('drop-into'); target = { folder: f2.dataset.path }; }
      else target = null;
    };
    const up = async () => {
      h.removeEventListener('pointermove', move);
      h.removeEventListener('pointerup', up);
      h.removeEventListener('pointercancel', up);
      row.classList.remove('dragging');
      clear();
      const b = allItems.find(x => x.id === id);
      if (!target || !b) return;
      try {
        const next = target.row
          ? await invoke('move_bookmark', { id, beforeId: target.row })
          : await invoke('update_bookmark', { id, title: b.title, url: b.url, folder: target.folder });
        await syncAfterMutation(next);
      } catch (err) { showToast(String(err)); }
    };
    h.addEventListener('pointermove', move);
    h.addEventListener('pointerup', up);
    h.addEventListener('pointercancel', up);
  }));
}

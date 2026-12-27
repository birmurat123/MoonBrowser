// MoonBrowser: single-row bookmarks bar with overflow dropdown, and roomy dark HTML menus
// (page / selection / link / image / editable right-click menus, tab and bookmark menus).
// Loaded AFTER features.js and app.js (defer), so it can extend the bookmarks bar renderer.

// ---------------------------------------------------------------------------
// Menu hole: the page view sits above the toolbar UI, so while an HTML menu is open a
// hole is cut out of the page host window exactly where the menu is drawn.
// ---------------------------------------------------------------------------
let moonMenuHoleKey = '';
let moonMenuHoleTimer = 0;
function moonSetMenuHole(rects) {
  const key = rects && rects.length ? JSON.stringify(rects) : '';
  if (key === moonMenuHoleKey) return;
  moonMenuHoleKey = key;
  if (key) invoke('set_menu_hole', { x: 0, y: 0, w: 0, h: 0, clear: false, holes: rects }).catch(() => {});
  else invoke('set_menu_hole', { x: 0, y: 0, w: 0, h: 0, clear: true, holes: [] }).catch(() => {});
}
// Cut one exact rounded hole per visible .moon-pop (no padding), so the page reaches the
// menu's rounded edge with no dark frame or corner patches around it.
function moonMenuHoleRects() {
  return [...document.querySelectorAll('.moon-pop')]
    .filter(el => !el.classList.contains('hidden'))
    .map(el => {
      const r = el.getBoundingClientRect();
      const radius = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
      return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), radius };
    })
    .filter(r => r.w > 0 && r.h > 0);
}
function moonSyncMenuHole() {
  moonSetMenuHole(moonMenuHoleRects());
  // Re-sync once the short open animation (scale) has finished.
  clearTimeout(moonMenuHoleTimer);
  moonMenuHoleTimer = setTimeout(() => moonSetMenuHole(moonMenuHoleRects()), 160);
}
function moonMiddleBackground() {
  return !snapshot || !snapshot.settings || snapshot.settings.middle_click_open_in_background !== false;
}

// ---------------------------------------------------------------------------
// Shared popup menu
// item: { label, hint, icon, disabled, action, run, sub: [items], sep }
// ---------------------------------------------------------------------------
const moonMenu = { root: null, pops: [], onClose: null, anchor: null };

function moonIcon(name) {
  const P = {
    folder: '<path d="M1.8 4.2c0-.8.6-1.4 1.4-1.4h3l1.4 1.5h5.2c.8 0 1.4.6 1.4 1.4v6.1c0 .8-.6 1.4-1.4 1.4H3.2c-.8 0-1.4-.6-1.4-1.4V4.2z"/>',
    globe: '<circle cx="8" cy="8" r="5.6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M2.6 8h10.8M8 2.4c1.8 1.7 2.6 3.6 2.6 5.6S9.8 11.9 8 13.6C6.2 11.9 5.4 10 5.4 8S6.2 4.1 8 2.4z" fill="none" stroke="currentColor" stroke-width="1.1"/>',
    plus: '<path d="M7.2 3h1.6v4.2H13v1.6H8.8V13H7.2V8.8H3V7.2h4.2z"/>',
    manage: '<path d="M3 4h10v1.5H3zM3 7.3h10v1.5H3zM3 10.6h10v1.5H3z"/>',
    chev: '<path d="M6 3.5L10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
  };
  const fill = name === 'folder' || name === 'plus' || name === 'manage' ? ' fill="currentColor"' : '';
  return '<svg class="mi-' + name + '" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"' + fill + '>' + (P[name] || '') + '</svg>';
}

function moonCloseMenus() {
  if (!moonMenu.pops.length) return;
  for (const p of moonMenu.pops) p.remove();
  moonMenu.pops = [];
  const cb = moonMenu.onClose;
  moonMenu.onClose = null;
  if (moonMenu.anchor) { moonMenu.anchor.classList.remove('bm-open'); moonMenu.anchor = null; }
  moonSyncMenuHole();
  if (cb) cb();
}

function moonBuildPop(items, level) {
  const pop = document.createElement('div');
  pop.className = 'moon-pop';
  pop.setAttribute('role', 'menu');
  pop.setAttribute('data-no-i18n', '');
  for (const it of items) {
    if (!it) continue;
    if (it.sep) {
      const s = document.createElement('div');
      s.className = 'mp-sep';
      pop.appendChild(s);
      continue;
    }
    if (it.header) {
      const h = document.createElement('div');
      h.className = 'mp-header';
      h.textContent = it.header;
      pop.appendChild(h);
      continue;
    }
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'mp-row' + (it.disabled ? ' disabled' : '') + (it.sub ? ' has-sub' : '');
    row.setAttribute('role', 'menuitem');
    if (it.disabled) row.setAttribute('aria-disabled', 'true');
    const ico = document.createElement('span');
    ico.className = 'mp-ico';
    if (it.iconHtml) ico.innerHTML = it.iconHtml;
    row.appendChild(ico);
    const lab = document.createElement('span');
    lab.className = 'mp-label';
    lab.textContent = it.label || '';
    row.appendChild(lab);
    if (it.hint) {
      const hint = document.createElement('span');
      hint.className = 'mp-hint';
      hint.textContent = it.hint;
      row.appendChild(hint);
    }
    if (it.sub) {
      const c = document.createElement('span');
      c.className = 'mp-chev';
      c.innerHTML = moonIcon('chev');
      row.appendChild(c);
    }
    if (it.title) row.title = it.title;
    row._item = it;
    pop.appendChild(row);
  }
  pop._level = level;
  pop.addEventListener('click', (e) => {
    const row = e.target.closest('.mp-row');
    if (!row || row.classList.contains('disabled')) return;
    const it = row._item;
    if (it.sub) { moonOpenSub(row, it, e); return; }
    moonActivateItem(it, e);
  });
  pop.addEventListener('auxclick', (e) => {
    if (e.button !== 1) return;
    const row = e.target.closest('.mp-row');
    if (!row || row.classList.contains('disabled')) return;
    e.preventDefault();
    const it = row._item;
    if (it.middle) { moonCloseMenus(); it.middle(); }
    else if (!it.sub) moonActivateItem(it, e);
  });
  pop.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const row = e.target.closest('.mp-row');
    if (row && row._item && row._item.context) row._item.context(e.clientX, e.clientY);
  });
  pop.addEventListener('mouseover', (e) => {
    const row = e.target.closest('.mp-row');
    if (!row) return;
    // close deeper submenus when hovering a sibling row
    while (moonMenu.pops.length > level + 1) moonMenu.pops.pop().remove();
    moonSyncMenuHole();
    if (row._item && row._item.sub && !row.classList.contains('disabled')) moonOpenSub(row, row._item, null);
  });
  document.body.appendChild(pop);
  moonMenu.pops.push(pop);
  if (typeof bmHydrateMenuFavicons === 'function') bmHydrateMenuFavicons(pop);
  return pop;
}

function moonActivateItem(it, e) {
  const newTab = e && (e.ctrlKey || e.metaKey);
  moonCloseMenus();
  if (newTab && it.middle) it.middle();
  else if (it.run) it.run();
}

function moonPlacePop(pop, x, y, anchorRect) {
  const vw = window.innerWidth, vh = window.innerHeight;
  pop.style.maxHeight = Math.max(160, vh - 12) + 'px';
  const r = pop.getBoundingClientRect();
  let left = x, top = y;
  if (anchorRect && left + r.width > vw - 6) left = anchorRect.left - r.width - 2;
  if (left + r.width > vw - 6) left = vw - r.width - 6;
  if (top + r.height > vh - 6) top = Math.max(6, Math.min(y, vh - r.height - 6));
  pop.style.left = Math.max(6, left) + 'px';
  pop.style.top = Math.max(6, top) + 'px';
}

function moonOpenSub(row, it, e) {
  const level = row.parentElement._level;
  while (moonMenu.pops.length > level + 1) moonMenu.pops.pop().remove();
  if (it.accordion) {
    // inline accordion (used for folders in the overflow list)
    const next = row.nextElementSibling;
    if (next && next.classList.contains('mp-accordion')) {
      next.remove();
      row.classList.remove('expanded');
      moonSyncMenuHole();
      return;
    }
    const box = document.createElement('div');
    box.className = 'mp-accordion';
    const inner = moonBuildAccordion(it.sub, row.parentElement._level);
    box.appendChild(inner);
    row.after(box);
    row.classList.add('expanded');
    moonSyncMenuHole();
    return;
  }
  const sub = moonBuildPop(typeof it.sub === 'function' ? it.sub() : it.sub, level + 1);
  const rr = row.getBoundingClientRect();
  moonPlacePop(sub, rr.right + 2, rr.top - 5, rr);
  moonSyncMenuHole();
}

function moonBuildAccordion(items, level) {
  const frag = document.createDocumentFragment();
  const holder = document.createElement('div');
  holder._level = level;
  for (const it of items) {
    if (!it) continue;
    if (it.sep) { const s = document.createElement('div'); s.className = 'mp-sep'; holder.appendChild(s); continue; }
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'mp-row' + (it.sub ? ' has-sub' : '');
    const ico = document.createElement('span');
    ico.className = 'mp-ico';
    ico.innerHTML = it.iconHtml || '';
    const lab = document.createElement('span');
    lab.className = 'mp-label';
    lab.textContent = it.label || '';
    row.append(ico, lab);
    if (it.sub) {
      const c = document.createElement('span');
      c.className = 'mp-chev mp-chev-down';
      c.innerHTML = moonIcon('chev');
      row.appendChild(c);
    }
    if (it.title) row.title = it.title;
    it.accordion = Boolean(it.sub);
    row._item = it;
    holder.appendChild(row);
  }
  holder.addEventListener('click', (e) => {
    const row = e.target.closest('.mp-row');
    if (!row) return;
    const it = row._item;
    if (it.sub) { moonOpenSub(row, it, e); return; }
    moonActivateItem(it, e);
  });
  holder.addEventListener('auxclick', (e) => {
    if (e.button !== 1) return;
    const row = e.target.closest('.mp-row');
    if (row && row._item && row._item.middle) { e.preventDefault(); moonCloseMenus(); row._item.middle(); }
  });
  holder.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    const row = e.target.closest('.mp-row');
    if (row && row._item && row._item.context) row._item.context(e.clientX, e.clientY);
  });
  frag.appendChild(holder);
  if (typeof bmHydrateMenuFavicons === 'function') bmHydrateMenuFavicons(holder);
  return frag;
}

// Open a menu at (x, y). anchorRight aligns the right edge to x.
function moonOpenMenu(items, x, y, opts = {}) {
  moonCloseMenus();
  const pop = moonBuildPop(items, 0);
  if (opts.alignRight) {
    const r = pop.getBoundingClientRect();
    x = x - r.width;
  }
  moonPlacePop(pop, x, y, null);
  if (opts.anchor) { moonMenu.anchor = opts.anchor; opts.anchor.classList.add('bm-open'); }
  moonMenu.onClose = opts.onClose || null;
  moonSyncMenuHole();
  const first = pop.querySelector('.mp-row:not(.disabled)');
  if (first && opts.focus) first.focus();
  return pop;
}

document.addEventListener('pointerdown', (e) => {
  if (!moonMenu.pops.length) return;
  if (moonMenu.pops.some(p => p.contains(e.target))) return;
  if (moonMenu.anchor && moonMenu.anchor.contains(e.target)) return;
  if (e.target.closest && e.target.closest('.bm-chip')) return;
  moonCloseMenus();
}, true);
document.addEventListener('keydown', (e) => {
  if (!moonMenu.pops.length) return;
  if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); moonCloseMenus(); return; }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const pop = moonMenu.pops[moonMenu.pops.length - 1];
    const rows = [...pop.querySelectorAll(':scope > .mp-row:not(.disabled), :scope > .mp-accordion .mp-row')];
    if (!rows.length) return;
    e.preventDefault();
    const i = rows.indexOf(document.activeElement);
    const n = e.key === 'ArrowDown' ? (i + 1) % rows.length : (i - 1 + rows.length) % rows.length;
    rows[n].focus();
  }
}, true);
window.addEventListener('blur', () => { if (moonMenu.pops.length) moonCloseMenus(); });
window.addEventListener('resize', () => { if (moonMenu.pops.length) moonCloseMenus(); });

// ---------------------------------------------------------------------------
// Bookmarks bar: one row, custom icons, overflow arrow + dropdown
// ---------------------------------------------------------------------------
let bmOverflowStart = Infinity;
let bmResizeObs = null;
let bmEntries = [];

function bmMiddleOpen(b) {
  bmOpen(b, moonMiddleBackground() ? 'bg' : 'new');
}

function bmBookmarkItem(b) {
  let host = '';
  try { host = new URL(b.url).hostname.replace(/^www\./, ''); } catch (_) {}
  const cachedFav = (typeof moonGetCachedFavicon === 'function') ? moonGetCachedFavicon(b.url) : null;
  const letter = escapeHtml((host || b.title || '?').charAt(0).toUpperCase());
  const favAttr = ' data-fav-url="' + escapeHtml(b.url || '') + '"';
  const iconHtml = cachedFav
    ? '<span class="bm-letter has-fav"' + favAttr + '><span class="fav-fallback">' + letter + '</span><img class="moon-fav-img" src="' + escapeHtml(cachedFav) + '" alt="" /></span>'
    : '<span class="bm-letter"' + favAttr + '><span class="fav-fallback">' + letter + '</span></span>';
  return {
    label: b.title || host || b.url,
    title: (b.title || '') + '\n' + b.url,
    iconHtml,
    run: () => bmOpen(b, 'here'),
    middle: () => bmMiddleOpen(b),
    context: (x, y) => bmShowBookmarkMenu(b, x, y),
  };
}

// Load site logos into bookmark rows of an open folder/overflow menu.
function bmHydrateMenuFavicons(rootEl) {
  if (!rootEl || typeof moonLoadFavicon !== 'function') return;
  rootEl.querySelectorAll('.bm-letter[data-fav-url]').forEach((el) => {
    const img = el.querySelector('img.moon-fav-img');
    if (img && !img._bmFavErr) {
      img._bmFavErr = true;
      img.addEventListener('error', () => { img.remove(); el.classList.remove('has-fav'); });
    }
    if (!img) moonLoadFavicon(el.dataset.favUrl, el, true);
  });
}

function bmFolderMenuItems(f) {
  const kids = bmFolderItems(f);
  return kids.length ? kids : [{ label: tr('No bookmarks here yet.'), disabled: true }];
}

function bmOverflowMenuItems() {
  const items = [];
  for (const en of bmEntries.slice(bmOverflowStart)) {
    if (en.folder) {
      const f = en.folder;
      items.push({ label: f.name, title: f.name + ' (' + bmCount(f) + ')', iconHtml: '<span class="bm-svg-folder">' + moonIcon('folder') + '</span>', sub: bmFolderMenuItems(f), accordion: true, context: (x, y) => bmShowFolderMenu(f, x, y) });
    } else items.push(bmBookmarkItem(en.bm));
  }
  if (!items.length) items.push({ label: tr('No bookmarks here yet.'), disabled: true });
  return items;
}

function bmFolderItems(node) {
  const out = [];
  for (const f of node.folders.values()) {
    const kids = bmFolderItems(f);
    out.push({
      label: f.name,
      title: f.name + ' (' + bmCount(f) + ')',
      iconHtml: '<span class="bm-svg-folder">' + moonIcon('folder') + '</span>',
      sub: kids.length ? kids : [{ label: tr('No bookmarks here yet.'), disabled: true }],
      context: (x, y) => bmShowFolderMenu(f, x, y),
    });
  }
  if (node.folders.size && node.items.length) out.push({ sep: true });
  for (const b of node.items) out.push(bmBookmarkItem(b));
  const total = bmCount(node);
  if (total > 1 && node.path) {
    out.push({ sep: true });
    out.push({ label: tr('Open all') + ' (' + Math.min(total, 20) + ')', iconHtml: moonIcon('globe'), run: () => bmHandleMenuAction('openall:' + node.path) });
  }
  return out;
}

async function bmShowBookmarkMenu(b, x, y) {
  const act = await moonOpenChoice([
    { label: tr('Open in new tab'), action: 'new' },
    { label: tr('Open link in background tab'), action: 'bg' },
    { label: tr('New Private Tab'), action: 'private' },
    { sep: true },
    { label: tr('Edit'), action: 'edit' },
    { label: tr('Delete'), action: 'delete' },
  ], x, y);
  if (act === 'new' || act === 'bg' || act === 'private') bmOpen(b, act);
  else if (act === 'edit') { bmMgr.editing = b.id; bmMgr.folder = null; if (openPanel !== 'bookmarks') togglePanel('bookmarks'); else renderPanel(); }
  else if (act === 'delete') { snapshot.bookmarks = await invoke('delete_bookmark', { id: b.id }); bmBarKey = ''; renderChrome(); if (openPanel === 'bookmarks') renderPanel(); }
}

async function bmShowFolderMenu(f, x, y) {
  const act = await moonOpenChoice([
    { label: tr('Open all') + ' (' + Math.min(bmCount(f), 20) + ')', action: 'openall' },
    { sep: true },
    { label: tr('Rename folder'), action: 'rename' },
    { label: tr('Delete folder'), action: 'delete' },
  ], x, y);
  if (act === 'openall') bmHandleMenuAction('openall:' + f.path);
  else if (act === 'rename' || act === 'delete') { bmMgr.folder = f.path; if (openPanel !== 'bookmarks') togglePanel('bookmarks'); else renderPanel(); }
}

// Context menu that resolves with the chosen action (HTML replacement for native menus).
function moonOpenChoice(items, x, y, opts = {}) {
  return new Promise((resolve) => {
    let chosen = null;
    const wrap = (list) => list.map(it => {
      if (!it || it.sep) return it;
      const next = Object.assign({}, it, { run: () => { chosen = it.action; } });
      if (Array.isArray(it.sub)) next.sub = wrap(it.sub);
      return next;
    });
    // Menus close before the chosen row runs, so resolve after that click finishes.
    moonOpenMenu(wrap(items), x, y, Object.assign({}, opts, { onClose: () => queueMicrotask(() => resolve(chosen)) }));
  });
}

function bmLayoutOverflow() {
  const bar = document.getElementById('bookmarks-bar');
  if (!bar || bar.classList.contains('hidden')) return;
  const strip = bar.querySelector('.bm-strip');
  const more = bar.querySelector('.bm-more');
  if (!strip || !more) return;
  const chips = [...strip.children];
  chips.forEach(c => { c.style.display = ''; });
  more.classList.add('hidden');
  bmOverflowStart = chips.length;
  if (strip.scrollWidth <= strip.clientWidth + 1) return;
  more.classList.remove('hidden');
  const avail = strip.clientWidth;
  let start = chips.length;
  for (let i = 0; i < chips.length; i++) {
    if (chips[i].offsetLeft + chips[i].offsetWidth > avail + 1) { start = i; break; }
  }
  for (let i = start; i < chips.length; i++) chips[i].style.display = 'none';
  bmOverflowStart = start;
}

function renderBookmarksBarV2(bmBar) {
  const bms = snapshot.bookmarks || [];
  const key = JSON.stringify([uiLang(), bms.map(b => [b.id, b.title, b.url, b.folder])]);
  if (!(key === bmBarKey && bmBar.childElementCount > 0)) {
    bmBarKey = key;
    moonCloseMenus();
    bmBar.innerHTML = '';
    bmBar.setAttribute('data-no-i18n', '');
    const root = bmTree(bms);
    const strip = document.createElement('div');
    strip.className = 'bm-strip';
    bmBar.appendChild(strip);
    bmEntries = [];

    for (const f of root.folders.values()) {
      bmEntries.push({ folder: f });
      const chip = document.createElement('button');
      chip.className = 'bm-chip bm-folder';
      f.chip = chip;
      chip.innerHTML = '<span class="bm-svg-folder">' + moonIcon('folder') + '</span><span class="bm-label"></span><span class="bm-caret">' + moonIcon('chev') + '</span>';
      chip.querySelector('.bm-label').textContent = f.name;
      chip.title = f.name + ' (' + bmCount(f) + ')';
      chip.addEventListener('click', () => {
        if (moonMenu.anchor === chip) { moonCloseMenus(); return; }
        const r = chip.getBoundingClientRect();
        moonOpenMenu(bmFolderMenuItems(f), r.left, r.bottom + 4, { anchor: chip });
      });
      chip.addEventListener('contextmenu', (e) => { e.preventDefault(); bmShowFolderMenu(f, e.clientX, e.clientY); });
      strip.appendChild(chip);
    }
    for (const b of root.items) {
      bmEntries.push({ bm: b });
      let host = '';
      try { host = new URL(b.url).hostname.replace(/^www\./, ''); } catch (_) {}
      const chip = document.createElement('button');
      chip.className = 'bm-chip';
      chip.innerHTML = '<span class="bm-letter"><span class="fav-fallback"></span></span><span class="bm-label"></span>';
      chip.querySelector('.fav-fallback').textContent = (host || b.title || '?').charAt(0).toUpperCase();
      if (typeof moonLoadFavicon === 'function') {
        moonLoadFavicon(b.url, chip.querySelector('.bm-letter'));
      }
      chip.querySelector('.bm-label').textContent = b.title || host || b.url;
      chip.title = (b.title || '') + '\n' + b.url;
      chip.addEventListener('click', (e) => bmOpen(b, (e.ctrlKey || e.metaKey) ? (moonMiddleBackground() ? 'bg' : 'new') : 'here'));
      chip.addEventListener('auxclick', (e) => { if (e.button === 1) { e.preventDefault(); bmMiddleOpen(b); } });
      chip.addEventListener('mousedown', (e) => { if (e.button === 1) e.preventDefault(); });
      chip.addEventListener('contextmenu', (e) => { e.preventDefault(); bmShowBookmarkMenu(b, e.clientX, e.clientY); });
      strip.appendChild(chip);
    }

    const more = document.createElement('button');
    more.className = 'bm-chip bm-more hidden';
    more.innerHTML = '<svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true"><path d="M4 3.5L8.5 8 4 12.5M8.5 3.5L13 8l-4.5 4.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    more.title = tr('More bookmarks');
    more.setAttribute('aria-label', tr('More bookmarks'));
    more.setAttribute('aria-haspopup', 'menu');
    more.addEventListener('click', () => {
      if (moonMenu.anchor === more) { moonCloseMenus(); return; }
      const items = bmOverflowMenuItems();
      const r = more.getBoundingClientRect();
      moonOpenMenu(items, r.right, r.bottom + 4, { anchor: more, alignRight: true });
    });
    bmBar.appendChild(more);

    const tools = document.createElement('div');
    tools.className = 'bm-tools';
    const add = document.createElement('button');
    add.className = 'bm-chip bm-tool';
    add.innerHTML = moonIcon('plus');
    add.title = tr('Bookmark this page');
    add.setAttribute('aria-label', tr('Bookmark this page'));
    add.addEventListener('click', async () => {
      const t = activeTab();
      if (!t || !/^https?:/.test(t.url || '')) { showToast(tr('Open a webpage first')); return; }
      if ((snapshot.bookmarks || []).some(b => b.url === t.url)) { showToast(tr('Already bookmarked')); return; }
      snapshot.bookmarks = await invoke('toggle_bookmark', { title: t.title || t.url, url: t.url });
      renderChrome();
    });
    const man = document.createElement('button');
    man.className = 'bm-chip bm-tool';
    man.innerHTML = moonIcon('manage');
    man.title = tr('Manage bookmarks');
    man.setAttribute('aria-label', tr('Manage bookmarks'));
    man.addEventListener('click', () => { if (openPanel !== 'bookmarks') togglePanel('bookmarks'); });
    tools.append(add, man);
    bmBar.appendChild(tools);

    if (!bmResizeObs && typeof ResizeObserver === 'function') {
      bmResizeObs = new ResizeObserver(() => bmLayoutOverflow());
      bmResizeObs.observe(bmBar);
    }
  }
  bmLayoutOverflow();
  if (typeof moonBackfillBookmarkFavicons === 'function') moonBackfillBookmarkFavicons(bms);
}
renderBookmarksBarFeature = renderBookmarksBarV2;

// ---------------------------------------------------------------------------
// Page right-click menu (replaces the small native web page menu on Windows)
// ---------------------------------------------------------------------------
function moonCopyText(text, toast) {
  if (!text) return;
  const done = () => { if (toast) showToast(tr(toast)); };
  if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done).catch(() => {});
}

function moonLooksLikeUrl(s) {
  const t = String(s || '').trim();
  if (!t || /\s/.test(t) || t.length > 2048) return false;
  if (/^https?:\/\/[^\s]+$/i.test(t)) return true;
  return /^(localhost|127\.0\.0\.1|\[[0-9a-f:]+\])(:\d+)?([\/?#].*)?$/i.test(t) || /^[\w-]+(\.[\w-]+)+(:\d+)?([\/?#][^\s]*)?$/.test(t);
}

function moonHighlightUrl(url, text) {
  const base = String(url || '').split('#')[0];
  const frag = encodeURIComponent(String(text || '').trim().replace(/\s+/g, ' ')).replace(/-/g, '%2D');
  return base + '#:~:text=' + frag;
}

function moonShort(s, n) {
  const t = String(s || '').replace(/\s+/g, ' ').trim();
  return t.length > n ? t.slice(0, n) + '\u2026' : t;
}

async function moonOpenSearch(text, where, privateSrc) {
  const q = String(text || '').trim().slice(0, 500);
  if (!q) return;
  let url = q;
  try { url = await invoke('search_url_for', { query: q }); } catch (_) {}
  if (where === 'window') invoke('open_url_in_new_window', { url, ghost: false }).catch(e => showToast(String(e)));
  else if (where === 'ghost') invoke('open_url_in_new_window', { url, ghost: true }).catch(e => showToast(String(e)));
  else invoke('create_tab', { url, incognito: Boolean(privateSrc) }).then(applySnapshot);
}

async function moonAddBookmark(tab) {
  if (!tab || !/^https?:/.test(tab.url || '')) { showToast(tr('Open a webpage first')); return; }
  if (!(snapshot.bookmarks || []).some(b => b.url === tab.url)) {
    snapshot.bookmarks = await invoke('toggle_bookmark', { title: tab.title || tab.url, url: tab.url });
  }
  const b = (snapshot.bookmarks || []).find(x => x.url === tab.url);
  if (b) { bmMgr.editing = b.id; bmMgr.folder = null; }
  if (openPanel !== 'bookmarks') togglePanel('bookmarks'); else renderPanel();
  renderChrome();
}

let moonQrLoader = null;
function moonLoadQr() {
  if (window.MoonQR) return Promise.resolve();
  if (!moonQrLoader) {
    moonQrLoader = new Promise((resolve) => {
      const s = document.createElement('script');
      s.src = 'qr.js';
      s.onload = () => resolve();
      s.onerror = () => resolve();
      document.head.appendChild(s);
    });
  }
  return moonQrLoader;
}

async function moonShowQr(url) {
  await moonLoadQr();
  moonCloseQr();
  const svg = window.MoonQR ? window.MoonQR.toSvg(url, 220) : '';
  const box = document.createElement('div');
  box.id = 'moon-qr-pop';
  box.className = 'moon-pop moon-qr';
  box.setAttribute('data-no-i18n', '');
  box.innerHTML = '<div class="mq-title"></div><div class="mq-img">' + svg + '</div><div class="mq-url"></div><div class="mq-actions"><button class="btn-secondary btn-sm" data-a="copy"></button><button class="btn-primary btn-sm" data-a="save"></button><button class="btn-ghost btn-sm" data-a="close">\u2715</button></div>';
  box.querySelector('.mq-title').textContent = tr('QR Code for this page');
  box.querySelector('.mq-url').textContent = url;
  box.querySelector('[data-a="copy"]').textContent = tr('Copy QR image');
  box.querySelector('[data-a="save"]').textContent = tr('Save PNG');
  box.querySelector('[data-a="close"]').setAttribute('aria-label', tr('Close'));
  document.body.appendChild(box);
  const topEl = document.getElementById('chrome-top');
  const top = topEl ? topEl.getBoundingClientRect().bottom : 80;
  const r = box.getBoundingClientRect();
  box.style.left = Math.max(8, (window.innerWidth - r.width) / 2) + 'px';
  box.style.top = Math.max(top + 12, (window.innerHeight - r.height) / 2) + 'px';
  moonSyncMenuHole();
  const toPng = () => new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const c = document.createElement('canvas');
      c.width = 512; c.height = 512;
      const ctx = c.getContext('2d');
      ctx.fillStyle = '#fff';
      ctx.fillRect(0, 0, 512, 512);
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(img, 0, 0, 512, 512);
      c.toBlob(b => resolve(b), 'image/png');
    };
    img.onerror = () => resolve(null);
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
  });
  box.addEventListener('click', async (e) => {
    const btn = e.target.closest('button[data-a]');
    if (!btn) return;
    const a = btn.dataset.a;
    if (a === 'close') { moonCloseQr(); return; }
    if (a === 'copy') {
      const blob = await toPng();
      try {
        if (blob && window.ClipboardItem) { await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]); showToast(tr('QR image copied')); }
        else { await navigator.clipboard.writeText(url); showToast(tr('Address copied')); }
      } catch (_) { moonCopyText(url, 'Address copied'); }
    } else if (a === 'save') {
      const blob = await toPng();
      if (!blob) return;
      const dest = await pickSavePath('moonbrowser-qr.png', [{ name: 'PNG image', extensions: ['png'] }]);
      if (!dest) return;
      const buf = new Uint8Array(await blob.arrayBuffer());
      let bin = '';
      for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
      try { await invoke('save_png_file', { path: dest, dataB64: btoa(bin) }); showToast(tr('QR code saved')); }
      catch (err) { showToast(String(err)); }
    }
  });
}

function moonCloseQr() {
  const el = document.getElementById('moon-qr-pop');
  if (el) { el.remove(); moonSyncMenuHole(); }
}
document.addEventListener('pointerdown', (e) => {
  const el = document.getElementById('moon-qr-pop');
  if (el && !el.contains(e.target)) moonCloseQr();
}, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') moonCloseQr(); }, true);

async function handlePageContextMenu(p) {
  if (!p) return;
  moonCloseQr();
  const tab = (snapshot.tabs || []).find(t => t.id === p.tab_id) || activeTab();
  const privateSrc = Boolean(tab && tab.incognito);
  const isGhost = Boolean(snapshot && snapshot.is_ghost_window);
  const pageUrl = String(p.page_url || (tab && tab.url) || '');
  const link = String(p.link || '');
  const src = String(p.src || '');
  const sel = String(p.selection || '').trim();
  const editable = Boolean(p.editable);
  const isImage = p.kind === 'image' && /^https?:|^data:image\//.test(src);
  const webLink = /^https?:\/\//.test(link);
  const tabId = p.tab_id || (tab && tab.id) || '';
  const page = (action, payload) => invoke('page_menu_action', { tabId, action, payload: payload || '' }).catch(e => showToast(String(e)));
  const isFs = document.body.classList.contains('browser-fullscreen');
  const items = [];

  if (editable) {
    items.push(
      { label: tr('Cut'), hint: 'Ctrl + X', disabled: !sel, run: () => page('cut') },
      { label: tr('Copy'), hint: 'Ctrl + C', disabled: !sel, run: () => page('copy') },
      { label: tr('Paste'), hint: 'Ctrl + V', run: () => page('paste') },
      { label: tr('Select all'), hint: 'Ctrl + A', run: () => page('select_all') },
    );
    if (sel) {
      items.push({ sep: true });
      items.push({ label: tr('Search for') + ' \u201c' + moonShort(sel, 28) + '\u201d', run: () => moonOpenSearch(sel, 'tab', privateSrc) });
      items.push({ label: tr('Translate selection'), run: () => page('translate_selection', sel) });
    }
    items.push({ sep: true });
    items.push({ label: tr('Inspect element'), hint: 'Ctrl + Shift + I', run: () => page('inspect', (p.page_x != null && p.page_y != null) ? (p.page_x + ',' + p.page_y) : '') });
  } else if (sel) {
    items.push({ label: tr('Search for') + ' \u201c' + moonShort(sel, 28) + '\u201d', run: () => moonOpenSearch(sel, 'tab', privateSrc) });
    if (!isGhost) items.push({ label: tr('Search in new window'), run: () => moonOpenSearch(sel, 'window', privateSrc) });
    if (!isGhost) items.push({ label: tr('Search in Ghost Window'), run: () => moonOpenSearch(sel, 'ghost', privateSrc) });
    items.push({ label: tr('Translate selection'), run: () => page('translate_selection', sel) });
    items.push({ sep: true });
    items.push({ label: tr('Copy'), hint: 'Ctrl + C', run: () => page('copy') });
    const urlLike = moonLooksLikeUrl(sel);
    items.push({ label: tr('Go to web address'), disabled: !urlLike, run: () => { if (urlLike) invoke('navigate', { input: sel.trim() }).then(applySnapshot); } });
    items.push({ label: tr('Copy link to highlight'), disabled: !/^https?:/.test(pageUrl), run: () => moonCopyText(moonHighlightUrl(pageUrl, sel), 'Link to highlight copied') });
    if (webLink) {
      items.push({ sep: true });
      items.push({ label: tr('Open link in new tab'), run: () => invoke('create_tab', { url: link, incognito: privateSrc }).then(applySnapshot) });
      items.push({ label: tr('Copy link address'), run: () => moonCopyText(link, 'Link copied') });
    }
    items.push({ sep: true });
    items.push({ label: tr('Print...'), hint: 'Ctrl + P', run: () => invoke('print_page') });
    items.push({ label: tr('Inspect element'), hint: 'Ctrl + Shift + I', run: () => page('inspect', (p.page_x != null && p.page_y != null) ? (p.page_x + ',' + p.page_y) : '') });
  } else {
    if (webLink) {
      items.push({ label: tr('Open link in new tab'), run: () => invoke('open_tab_background', { url: link, incognito: privateSrc }).then(applySnapshot).then(() => showToast(tr('Opened in background'))) });
      if (!isGhost) items.push({ label: tr('Open link in new window'), run: () => invoke('open_url_in_new_window', { url: link, ghost: false }).catch(e => showToast(String(e))) });
      if (!isGhost) items.push({ label: tr('Open link in Ghost Window'), run: () => invoke('open_url_in_new_window', { url: link, ghost: true }).catch(e => showToast(String(e))) });
      if (!isGhost && !privateSrc) items.push({ label: tr('Open link in Private tab'), run: () => invoke('create_tab', { url: link, incognito: true }).then(applySnapshot) });
      if (!isGhost && !privateSrc && snapshot && Array.isArray(snapshot.containers) && snapshot.containers.length > 0) {
        items.push({
          label: tr('Open link in Container'),
          sub: snapshot.containers.map(c => ({
            label: (c.icon ? c.icon + ' ' : '') + c.name,
            run: () => invoke('create_tab', { url: link, incognito: false, containerId: c.id }).then(applySnapshot),
          })),
        });
      }
      items.push({ sep: true });
      items.push({ label: tr('Copy link address'), run: () => moonCopyText(link, 'Link copied') });
      items.push({ label: tr('Copy clean link'), run: async () => { const c = await invoke('clean_url', { url: link }); moonCopyText(c, 'Clean link copied'); } });
      items.push({ sep: true });
    }
    if (isImage) {
      items.push({ label: tr('Open image in new tab'), disabled: !/^https?:/.test(src), run: () => invoke('open_tab_background', { url: src, incognito: privateSrc }).then(applySnapshot) });
      items.push({ label: tr('Save image as...'), run: () => page('save_media', src) });
      items.push({ label: tr('Copy image'), run: () => page('copy_image') });
      items.push({ label: tr('Copy image address'), run: () => moonCopyText(src, 'Image address copied') });
      items.push({ sep: true });
    }
    if (p.kind === 'video' || p.kind === 'audio') {
      if (/^https?:/.test(src)) {
        items.push({ label: tr('Copy media address'), run: () => moonCopyText(src, 'Address copied') });
        items.push({ label: tr('Save media as...'), run: () => page('save_media', src) });
        items.push({ sep: true });
      }
    }
    items.push({ label: tr('Back'), hint: 'Alt + Left', disabled: !p.can_back, run: () => invoke('nav_back') });
    items.push({ label: tr('Forward'), hint: 'Alt + Right', disabled: !p.can_forward, run: () => invoke('nav_forward') });
    items.push({ label: tr('Reload'), hint: 'F5', run: () => invoke('nav_reload') });
    items.push({ sep: true });
    items.push({ label: tr('Add to bookmarks...'), hint: 'Ctrl + D', run: () => moonAddBookmark(tab) });
    items.push({ label: isFs ? tr('Exit full screen') : tr('Enter full screen'), hint: 'F11', run: () => invoke(isFs ? 'exit_fullscreen' : 'toggle_fullscreen') });
    items.push({ sep: true });
    items.push({ label: tr('Copy address'), run: () => moonCopyText(pageUrl, 'Address copied') });
    items.push({ label: tr('Copy clean link'), hint: 'Ctrl + Shift + C', run: async () => { const c = await invoke('clean_url', { url: pageUrl }); moonCopyText(c, 'Clean link copied'); } });
    items.push({ label: tr('Save as...'), hint: 'Ctrl + S', run: () => page('save_as') });
    items.push({ label: tr('Save as PDF...'), run: () => savePageAsPdf() });
    items.push({ label: tr('Toggle Reader Mode'), hint: 'Ctrl + Shift + R', disabled: !/^https?:/.test(pageUrl), run: () => invoke('toggle_reader_mode').catch(() => {}) });
    items.push({ label: tr('Picture-in-Picture'), disabled: !/^https?:/.test(pageUrl), run: () => invoke('trigger_pip').catch(() => {}) });
    items.push({ label: tr('Block this element'), disabled: !/^https?:/.test(pageUrl), run: () => invoke('start_element_picker').catch(() => {}) });
    items.push({ label: tr('Force dark page'), run: () => invoke('toggle_site_force_dark').then(applySnapshot) });
    items.push({ label: tr('Print...'), hint: 'Ctrl + P', run: () => invoke('print_page') });
    items.push({ sep: true });
    items.push({ label: tr('Create QR Code for this page'), disabled: !/^https?:/.test(pageUrl), run: () => moonShowQr(pageUrl) });
    items.push({ label: tr('Translate page'), run: () => translateActivePageSmart() });
    items.push({ sep: true });
    items.push({ label: tr('View page source'), hint: 'Ctrl + U', disabled: !/^https?:/.test(pageUrl), run: () => page('view_source') });
    items.push({ label: tr('Inspect element'), hint: 'Ctrl + Shift + I', run: () => page('inspect', (p.page_x != null && p.page_y != null) ? (p.page_x + ',' + p.page_y) : '') });
    items.push({ label: tr('Console'), hint: 'Ctrl + Shift + J', run: () => page('console') });
  }
  moonOpenMenu(items, Number(p.x) || 0, Number(p.y) || 0);
}

async function bindMoonMenuEvents() {
  try {
    await listen('page-context-menu', (ev) => handlePageContextMenu(ev.payload));
    await listen('page-menu-dismiss', () => { moonCloseMenus(); moonCloseQr(); });
    await listen('moon-selection-translated', (ev) => {
      const p = ev.payload || {};
      if (p.status === 'done') showActionToast(tr('Selection translated'), []);
      else if (p.status === 'unavailable' || p.status === 'error') offerOnlineTranslation('On-device translation is unavailable.');
    });
  } catch (_) {}
}
bindMoonMenuEvents();

// ---------------------------------------------------------------------------
// Tab right-click menu: same roomy dark HTML menu
// ---------------------------------------------------------------------------
async function moonShowTabMenu(t, x, y) {
  const tabs = snapshot.tabs || [];
  const isHub = t.url === 'moon://gaming' || t.url === 'moon://ai' || t.url === 'moon://movies';
  let items;
  if (isHub) items = [{ label: tr('Disable in Settings'), action: 'open_settings_hubs' }];
  else {
    items = [
      { label: t.pinned ? tr('Unpin Tab') : tr('Pin Tab'), action: 'pin' },
      { label: t.muted ? tr('Unmute Tab') : tr('Mute Tab'), action: 'mute' },
      { label: snapshot.secondary_tab_id === t.id ? tr('Exit Split View') : tr('Open in Split View'), action: 'split' },
      { label: tr('Duplicate Tab'), action: 'duplicate' },
    ];
    if (!snapshot.is_ghost_window && tabs.length > 1) items.push({ label: tr('Move Tab to New Window'), action: 'detach' });
    items.push({ sep: true });
    const groupSub = [];
    for (const g of (snapshot.tab_groups || [])) {
      groupSub.push({
        label: (t.group_id === g.id ? '✓ ' : '') + g.name,
        action: 'group_id:' + g.id,
      });
    }
    if (groupSub.length) groupSub.push({ sep: true });
    groupSub.push({ label: tr('Purple'), action: 'group:purple' });
    groupSub.push({ label: tr('Red'), action: 'group:red' });
    groupSub.push({ label: tr('Teal'), action: 'group:teal' });
    groupSub.push({ label: tr('Amber'), action: 'group:amber' });
    groupSub.push({ sep: true });
    groupSub.push({ label: tr('+ New Tab Group...'), action: 'group_new' });
    if (t.group_id) groupSub.push({ label: tr('Remove from Group'), action: 'group:none' });
    items.push({ label: tr('Add to Tab Group'), sub: groupSub });

    if (!snapshot.is_ghost_window && Array.isArray(snapshot.workspaces) && snapshot.workspaces.length > 1) {
      const curWs = t.workspace_id || 'general';
      const wsSub = snapshot.workspaces
        .filter(w => w.id !== curWs)
        .map(w => ({ label: (w.icon ? w.icon + ' ' : '') + w.name, action: 'ws:' + w.id }));
      if (wsSub.length) {
        items.push({ label: tr('Move to Workspace'), sub: wsSub });
      }
    }
    items.push({ sep: true });
    items.push({ label: tr('Sleep Tab'), action: 'sleep' });
    items.push({ label: tr('Close Tab'), action: 'close' });
    if (tabs.length > 1) {
      items.push({ label: tr('Close Other Tabs'), action: 'close_others' });
      items.push({ label: tr('Close Tabs to the Right'), action: 'close_right' });
    }
  }
  const act = await moonOpenChoice(items, x, y);
  if (act) handleTabContextAction(t.id, act);
}


// ---------------------------------------------------------------------------
// Download-started flyout: a small card under the Downloads button that appears for a
// few seconds whenever a new download begins. It uses the .moon-pop class, so the menu
// hole exposes it above the page view without hiding or blanking the page. No timers run
// while it is hidden, and it never takes focus from the page.
// ---------------------------------------------------------------------------
const dlPop = { el: null, timer: 0, deadline: 0, left: 4000, hover: false, id: null, seen: null, busy: false, again: false };
const DL_POP_MS = 4000;

function dlPopBytes(n) {
  n = Number(n) || 0;
  if (n < 1024) return n + ' B';
  if (n < 1024 * 1024) return (n / 1024).toFixed(0) + ' KB';
  if (n < 1024 * 1024 * 1024) return (n / (1024 * 1024)).toFixed(1) + ' MB';
  return (n / (1024 * 1024 * 1024)).toFixed(2) + ' GB';
}

function hideDownloadStartedPop() {
  clearTimeout(dlPop.timer);
  dlPop.timer = 0;
  if (!dlPop.el) return;
  dlPop.el.remove();
  dlPop.el = null;
  dlPop.id = null;
  dlPop.hover = false;
  moonSyncMenuHole();
}

function dlPopArm(ms) {
  clearTimeout(dlPop.timer);
  dlPop.timer = 0;
  dlPop.left = ms;
  dlPop.deadline = Date.now() + ms;
  if (!dlPop.hover) dlPop.timer = setTimeout(hideDownloadStartedPop, ms);
}

function dlPopPlace(el) {
  const btn = document.getElementById('btn-panel-downloads');
  const w = el.offsetWidth || 300;
  let left = window.innerWidth - w - 12;
  let top = 48;
  if (btn && btn.getClientRects().length) {
    const r = btn.getBoundingClientRect();
    left = r.right - w;
    top = r.bottom + 8;
  }
  el.style.left = Math.round(Math.max(8, Math.min(window.innerWidth - w - 8, left))) + 'px';
  el.style.top = Math.round(top) + 'px';
}

function dlPopUpdate(d) {
  const el = dlPop.el;
  if (!el || !d) return;
  const name = el.querySelector('.dlp-name');
  if (name.textContent !== (d.filename || '')) { name.textContent = d.filename || ''; name.title = d.filename || ''; }
  const bar = el.querySelector('.dlp-bar');
  const fill = el.querySelector('.dlp-fill');
  const meta = el.querySelector('.dlp-meta');
  const total = Number(d.total_bytes) || 0;
  const rec = Number(d.bytes_received) || 0;
  const done = d.state === 'completed' || d.state === 'missing';
  bar.classList.toggle('dlp-indet', !done && total <= 0 && d.state === 'in_progress');
  bar.classList.toggle('dlp-stopped', d.state === 'paused' || d.state === 'interrupted' || d.state === 'cancelled');
  const pct = done ? 100 : (total > 0 ? Math.max(0, Math.min(100, (rec / total) * 100)) : 0);
  fill.style.width = pct.toFixed(1) + '%';
  let text = '';
  if (done) text = dlPopBytes(total > 0 ? total : rec);
  else if (total > 0) text = dlPopBytes(rec) + ' / ' + dlPopBytes(total) + '  \u00b7  ' + Math.floor(pct) + '%';
  else if (rec > 0) text = dlPopBytes(rec);
  if (meta.textContent !== text) meta.textContent = text;
}

function showDownloadStartedPop(d) {
  if (typeof openPanel !== 'undefined' && openPanel === 'downloads') return;
  if (!dlPop.el) {
    const el = document.createElement('div');
    el.id = 'dl-started-pop';
    el.className = 'moon-pop dl-started-pop';
    el.setAttribute('role', 'status');
    el.setAttribute('aria-live', 'polite');
    el.setAttribute('data-no-i18n', '');
    el.tabIndex = -1;
    el.innerHTML = '<div class="dlp-icon" aria-hidden="true"><svg viewBox="0 0 16 16" width="18" height="18" fill="none"><path d="M8 2.5v7.8M5.2 7.6 8 10.5l2.8-2.9M3 13h10" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></div>'
      + '<div class="dlp-body"><div class="dlp-title"></div><div class="dlp-name"></div><div class="dlp-bar"><div class="dlp-fill"></div></div><div class="dlp-meta"></div></div>'
      + '<button type="button" class="dlp-close" tabindex="-1">\u2715</button>';
    el.querySelector('.dlp-close').addEventListener('click', (e) => { e.stopPropagation(); hideDownloadStartedPop(); });
    el.addEventListener('click', () => {
      hideDownloadStartedPop();
      if (typeof togglePanel === 'function' && openPanel !== 'downloads') togglePanel('downloads');
    });
    el.addEventListener('mouseenter', () => {
      if (!dlPop.el) return;
      dlPop.hover = true;
      if (dlPop.timer) { dlPop.left = Math.max(1200, dlPop.deadline - Date.now()); clearTimeout(dlPop.timer); dlPop.timer = 0; }
    });
    el.addEventListener('mouseleave', () => {
      if (!dlPop.el) return;
      dlPop.hover = false;
      dlPopArm(dlPop.left);
    });
    // Keep keyboard focus on the page: never let a click inside the card move focus here.
    el.addEventListener('mousedown', (e) => e.preventDefault());
    document.body.appendChild(el);
    dlPop.el = el;
  }
  dlPop.id = d.id;
  dlPop.el.querySelector('.dlp-title').textContent = tr('Download started');
  dlPop.el.querySelector('.dlp-close').setAttribute('aria-label', tr('Close'));
  dlPop.el.querySelector('.dlp-close').title = tr('Close');
  dlPop.el.title = tr('Downloads');
  dlPopUpdate(d);
  dlPopPlace(dlPop.el);
  dlPop.hover = dlPop.el.matches(':hover');
  dlPopArm(DL_POP_MS);
  moonSyncMenuHole();
}

async function dlPopCheck() {
  if (dlPop.busy) { dlPop.again = true; return; }
  dlPop.busy = true;
  try {
    const list = await invoke('get_downloads');
    const items = Array.isArray(list) ? list : [];
    if (!dlPop.seen) {
      dlPop.seen = new Set(items.map(d => d.id));
    } else {
      const fresh = items.filter(d => d && d.id && !dlPop.seen.has(d.id));
      for (const d of items) dlPop.seen.add(d.id);
      if (fresh.length) {
        fresh.sort((a, b) => (b.started_at || 0) - (a.started_at || 0));
        showDownloadStartedPop(fresh[0]);
      } else if (dlPop.el) {
        const cur = items.find(d => d.id === dlPop.id);
        if (cur) dlPopUpdate(cur); else hideDownloadStartedPop();
      }
    }
  } catch (_) {
  } finally {
    dlPop.busy = false;
    if (dlPop.again) { dlPop.again = false; dlPopCheck(); }
  }
}

(function initDownloadStartedPop() {
  dlPopCheck();
  listen('downloads-changed', () => { dlPopCheck(); });
  const origTogglePanel = typeof togglePanel === 'function' ? togglePanel : null;
  if (origTogglePanel) {
    togglePanel = function (name) {
      const r = origTogglePanel.apply(this, arguments);
      if (dlPop.el && openPanel === 'downloads') hideDownloadStartedPop();
      return r;
    };
  }
  window.addEventListener('resize', () => { if (dlPop.el) { dlPopPlace(dlPop.el); moonSyncMenuHole(); } });
})();

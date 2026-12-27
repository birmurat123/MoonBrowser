// Address-bar and palette ranking. Local only: tabs, bookmarks, and history already on this device.
(function (root) {
  function moonMatchScore(query, title, url) {
    const q = String(query || '').trim().toLowerCase();
    if (!q) return 0;
    const t = String(title || '').toLowerCase();
    const u = String(url || '').toLowerCase();
    if (!t && !u) return 0;
    if (u === q || t === q) return 100;
    if (t.startsWith(q) || u.startsWith(q)) return 80;
    const host = u.replace(/^https?:\/\//, '');
    if (host.startsWith(q) || host.startsWith('www.' + q)) return 75;
    if (t.includes(q) || u.includes(q)) return 40;
    return 0;
  }

  function moonRankOmnibox(query, sources) {
    const q = String(query || '').trim();
    const limit = (sources && sources.limit) || 8;
    if (!q) return [];
    const seen = new Set();
    const hits = [];
    const push = (kind, title, url, tabId, bonus) => {
      const score = moonMatchScore(q, title, url);
      if (!score) return;
      const key = String(url || '').toLowerCase();
      if (!key || seen.has(key)) return;
      seen.add(key);
      hits.push({
        kind,
        title: String(title || url || ''),
        url: String(url || ''),
        tabId: tabId || null,
        score: score + bonus,
      });
    };
    for (const tab of (sources && sources.tabs) || []) {
      if (!tab || tab.url === 'moon://newtab') continue;
      push('tab', tab.title, tab.url, tab.id, 12);
    }
    for (const bm of (sources && sources.bookmarks) || []) {
      if (!bm) continue;
      push('bookmark', bm.title, bm.url, null, 6);
    }
    if (!sources || sources.includeHistory !== false) {
      for (const h of (sources && sources.history) || []) {
        if (!h) continue;
        push('history', h.title, h.url, null, 0);
      }
    }
    hits.sort((a, b) => b.score - a.score || a.title.localeCompare(b.title));
    return hits.slice(0, limit);
  }

  function moonOpenMode(ev, middleOpensBackground) {
    const wantsNew = Boolean(ev && (ev.button === 1 || ev.ctrlKey || ev.metaKey));
    if (!wantsNew) return 'here';
    return middleOpensBackground === false ? 'new' : 'bg';
  }

  function moonShortcutAddressOk(raw) {
    const s = String(raw || '').trim();
    if (!s || s.length > 2048) return false;
    if (/[\u0000-\u001f\u007f]/.test(s)) return false;
    if (/^(javascript|data|file|vbscript|blob):/i.test(s)) return false;
    return true;
  }

  function moonFilterLibrary(items, query) {
    const q = String(query || '').trim().toLowerCase();
    const out = [];
    for (const item of items || []) {
      if (!item) continue;
      if (!q) {
        out.push(item);
        continue;
      }
      const title = String(item.title || '').toLowerCase();
      const url = String(item.url || '').toLowerCase();
      const folder = String(item.folder || '').toLowerCase();
      if (title.includes(q) || url.includes(q) || folder.includes(q)) out.push(item);
    }
    return out;
  }

  root.moonMatchScore = moonMatchScore;
  root.moonRankOmnibox = moonRankOmnibox;
  root.moonOpenMode = moonOpenMode;
  root.moonShortcutAddressOk = moonShortcutAddressOk;
  root.moonFilterLibrary = moonFilterLibrary;
})(typeof window !== 'undefined' ? window : globalThis);

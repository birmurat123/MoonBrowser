const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const dialog = window.__TAURI__.dialog;

let snapshot = null;
let openPanel = null; // null | 'shields' | 'control' | 'qr' | 'bookmarks' | 'history' | 'downloads' | 'vault' | 'settings'
let pendingSavePwd = null;
let pendingHttpsWarning = null;
let pendingSafeGuardWarning = null;
let pendingDangerDownload = null;
let pendingTabHang = null;
let onboardingOpen = false;
let onboardingStep = 1; // 1 | 2 | 3
let onboardingSources = [];
let onboardingSourcesLoaded = false;
let onboardingSelectedIds = new Set();
let onboardingImportOpts = {
  bookmarks: true,
  history: true,
  passwords: true,
  tabs: true,
  autofill: true,
  search_engines: true,
  cookies: false,
};
let onboardingImporting = false;
let onboardingImportProgress = null;
let onboardingImportSummary = null;
let onboardingImportMsg = '';
let onboardingFromSettings = false;
let onboardingPreset = 'moon_purple';
let onboardingAccent = '#7c8cff';
let defaultPromptDismissedSession = false;
let pendingUpdatePrompt = null; // UpdateInfo while the update modal is open
let updateDownloading = false;
let lastUpdateCheck = null;
let ghostTorStatus = null;
let vaultEntries = [];
let vaultSearch = '';
let vaultEditing = null;
let breachResults = {}; // entryId -> { loading, count, error }
let totpPollTimer = null;
let totpCodes = {}; // entryId -> { code, remaining_secs, period }
let lastSyncEvent = null;
let clipClearTimer = null;
let lastSensitiveCopied = '';

function clearSensitiveClipboardNow() {
  if (clipClearTimer) {
    clearTimeout(clipClearTimer);
    clipClearTimer = null;
  }
  const secret = lastSensitiveCopied;
  lastSensitiveCopied = '';
  if (!secret || !navigator.clipboard) return;
  navigator.clipboard.readText().then((cur) => {
    if (cur === secret) navigator.clipboard.writeText('').catch(() => {});
  }).catch(() => {
    navigator.clipboard.writeText('').catch(() => {});
  });
}

function copySensitiveText(secret, label) {
  if (!secret) return;
  navigator.clipboard.writeText(secret).then(() => {
    lastSensitiveCopied = secret;
    if (clipClearTimer) clearTimeout(clipClearTimer);
    clipClearTimer = setTimeout(clearSensitiveClipboardNow, 30000);
    showToast(`${label} copied (auto-clears in 30s)`);
  }).catch(() => {
    showToast(tr('Clipboard copy failed'));
  });
}
let toastTimer = null;
let controlPollTimer = null;
let ntpClockTimer = null;
let paletteOpen = false;
let paletteTabOnly = false;
let paletteItems = [];
let paletteSelectedIdx = 0;
let findBarOpen = false;
let cachedHistory = [];
let omniboxSuggestOpen = false;
let omniboxSuggestItems = [];
let omniboxSuggestIdx = -1;
let omniboxSuggestTimer = null;
let tabContextMenuOpen = false;

// --- Subtle Optional UI Sounds (strictly OFF by default, lazy AudioContext) ---
let uiAudioCtx = null;
function playUiSound(kind) {
  if (!snapshot || !snapshot.settings || !snapshot.settings.ui_sounds_enabled) return;
  try {
    if (!uiAudioCtx) {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return;
      uiAudioCtx = new AC();
    }
    if (uiAudioCtx.state === 'suspended') uiAudioCtx.resume();
    const osc = uiAudioCtx.createOscillator();
    const gain = uiAudioCtx.createGain();
    const now = uiAudioCtx.currentTime;
    const freqMap = { new_tab: 560, close_tab: 320, switch: 440, click: 500 };
    osc.type = 'sine';
    osc.frequency.setValueAtTime(freqMap[kind] || 460, now);
    osc.frequency.exponentialRampToValueAtTime((freqMap[kind] || 460) * 1.15, now + 0.025);
    gain.gain.setValueAtTime(0.025, now);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.035);
    osc.connect(gain);
    gain.connect(uiAudioCtx.destination);
    osc.start(now);
    osc.stop(now + 0.04);
  } catch (_) {}
}

// --- Helpers ---

let moonAskOpen = false;

function moonAskText(title, initial) {
  return new Promise((resolve) => {
    const existing = document.getElementById('moon-ask');
    if (existing) existing.remove();
    moonAskOpen = true;
    syncLayoutInsets(true);
    const box = document.createElement('div');
    box.id = 'moon-ask';
    box.className = 'moon-ask';
    box.innerHTML = `
      <div class="moon-ask-card">
        <strong></strong>
        <input type="text" maxlength="28" />
        <div class="row">
          <button type="button" class="btn-primary btn-sm" data-ok>${escapeHtml(tr('Save'))}</button>
          <button type="button" class="btn-ghost btn-sm" data-cancel>${escapeHtml(tr('Cancel'))}</button>
        </div>
      </div>`;
    box.querySelector('strong').textContent = title;
    const input = box.querySelector('input');
    input.value = initial || '';
    const finish = (value) => {
      box.remove();
      moonAskOpen = false;
      syncLayoutInsets(true);
      resolve(value);
    };
    box.querySelector('[data-ok]').addEventListener('click', () => finish(input.value));
    box.querySelector('[data-cancel]').addEventListener('click', () => finish(null));
    box.addEventListener('click', (e) => { if (e.target === box) finish(null); });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); finish(input.value); }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); finish(null); }
    });
    document.body.appendChild(box);
    input.focus();
    input.select();
  });
}

function showToast(msg) {
  const el = document.getElementById('toast');
  el.textContent = typeof tr === 'function' ? tr(msg) : msg;
  el.classList.remove('hidden');
  if (typeof placeChromeToast === 'function') placeChromeToast(el);
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add('hidden'), 2600);
}

function escapeHtml(s) {
  return String(s || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function activeTab() {
  if (!snapshot) return null;
  return snapshot.tabs.find(t => t.id === snapshot.active_tab_id) || snapshot.tabs[0] || null;
}

function hexToRgba(hex, alpha) {
  const h = (hex || '#7c8cff').replace('#', '');
  if (h.length !== 6) return `rgba(124, 140, 255, ${alpha})`;
  const r = parseInt(h.slice(0, 2), 16);
  const g = parseInt(h.slice(2, 4), 16);
  const b = parseInt(h.slice(4, 6), 16);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

function isHubUrl(u) { return u === 'moon://gaming' || u === 'moon://ai' || u === 'moon://movies'; }

let lastThemeKey = '';
function applyThemeFromSettings(s) {
  if (!s) return;
  const themeKey = `${s.theme_preset || ''}|${s.accent_color || ''}|${s.vertical_tabs ? 1 : 0}|${s.high_contrast ? 1 : 0}|${s.ui_scale || 100}|${s.compact_tabs ? 1 : 0}|${s.smooth_animations === false ? 0 : 1}|${s.show_toolbar_split_btn === false ? 0 : 1}|${s.show_toolbar_cmd_btn === false ? 0 : 1}|${s.show_toolbar_control_btn === false ? 0 : 1}|${s.show_toolbar_copy_clean_btn === false ? 0 : 1}|${s.show_shield_badge_count === false ? 0 : 1}`;
  if (themeKey === lastThemeKey) return;
  lastThemeKey = themeKey;
  let preset = s.theme_preset || 'moon_purple';
  if (preset === 'gx_red') preset = 'eclipse_red';
  if (preset === 'cyber_teal') preset = 'nebula_teal';
  document.body.dataset.theme = preset;
  let accent = s.accent_color || '#7c8cff';
  if (preset === 'moon_purple' && !s.accent_color) accent = '#7c8cff';
  if (preset === 'eclipse_red' && !s.accent_color) accent = '#fa1e4e';
  if (preset === 'nebula_teal' && !s.accent_color) accent = '#00e5c0';
  document.documentElement.style.setProperty('--accent', accent);
  document.documentElement.style.setProperty('--accent-hover', accent);
  document.documentElement.style.setProperty('--accent-soft', hexToRgba(accent, 0.16));
  document.body.classList.toggle('vertical-tabs', Boolean(s.vertical_tabs));
  document.body.classList.toggle('high-contrast', Boolean(s.high_contrast));
  document.body.classList.toggle('compact-tabs', Boolean(s.compact_tabs));
  document.body.classList.toggle('reduce-motion', s.smooth_animations === false);
  const toggleBtn = (id, show) => { const el = document.getElementById(id); if (el) el.classList.toggle('hidden', !show); };
  toggleBtn('btn-split-screen', s.show_toolbar_split_btn !== false);
  toggleBtn('btn-cmd-palette', s.show_toolbar_cmd_btn !== false);
  toggleBtn('btn-panel-control', s.show_toolbar_control_btn !== false);
  toggleBtn('btn-copy-clean', s.show_toolbar_copy_clean_btn !== false);
  toggleBtn('shield-count', s.show_shield_badge_count !== false);
  // Reader Mode button visibility is controlled per-tab in renderChrome (shown on http/https)
  toggleBtn('btn-cinema-dimmer', Boolean(s.cinema_dimmer_enabled));
  toggleBtn('btn-audio-boost', Boolean(s.audio_boost_enabled));
  toggleBtn('btn-copy-markdown', Boolean(s.quick_copy_markdown_enabled));
  const scaleStr = String(s.ui_scale || 100);
  if (document.body.dataset.uiScale !== scaleStr) {
    document.body.dataset.uiScale = scaleStr;
    if (typeof syncLayoutInsets === 'function') syncLayoutInsets(true);
  }
}

// --- Layout Insets & Chrome Metrics ---

let lastInsetsKey = '';
let lastMetricsKey = '';

function syncChromeMetrics(force = false) {
  const tabBar = document.getElementById('tab-bar');
  const maxBtn = document.getElementById('btn-win-max');
  if (!tabBar || !maxBtn) return;
  const tabRect = tabBar.getBoundingClientRect();
  const maxRect = maxBtn.getBoundingClientRect();
  if (tabRect.height < 20 || maxRect.width < 10) return;

  const key = `${tabRect.height.toFixed(2)}|${maxRect.left.toFixed(2)}|${maxRect.top.toFixed(2)}|${maxRect.right.toFixed(2)}|${maxRect.bottom.toFixed(2)}`;
  if (!force && key === lastMetricsKey) return;
  lastMetricsKey = key;
  invoke('set_chrome_metrics', {
    tabBarHeight: tabRect.height,
    maxLeft: maxRect.left,
    maxTop: maxRect.top,
    maxRight: maxRect.right,
    maxBottom: maxRect.bottom,
  });
}

function syncLayoutInsets(force = false) {
  const topEl = document.getElementById('chrome-top');
  const topHeight = topEl.getBoundingClientRect().bottom;
  if (topHeight < 36) return;

  const verticalOn = Boolean(snapshot && snapshot.settings && snapshot.settings.vertical_tabs);
  const left = verticalOn ? 224 : 0;
  const dtSt = typeof window.moonDevToolsState === 'function' ? window.moonDevToolsState() : { open: false, width: 0 };
  const dtRight = dtSt.open ? dtSt.width : 0;
  const right = openPanel ? 380 : 0;
  const totalRight = right + dtRight;
  const isGhost = Boolean(snapshot && snapshot.is_ghost_window);
  const ghostSt = ghostTorStatus || (snapshot && snapshot.ghost_tor_status);
  const actTab = activeTab();
  const ghostBlocking = isGhost && (!ghostSt || !ghostSt.ready) && actTab && actTab.url && actTab.url !== 'moon://newtab';
  const overlayOpen = Boolean(pendingUpdatePrompt || pendingHttpsWarning || pendingSafeGuardWarning || pendingDangerDownload || pendingTabHang || paletteOpen || ghostBlocking || onboardingOpen || moonAskOpen);

  const sidePanel = document.getElementById('side-panel');
  const httpsOverlay = document.getElementById('https-overlay');
  const safeguardOverlay = document.getElementById('safeguard-overlay');
  const dangerOverlay = document.getElementById('danger-dl-overlay');
  const hangOverlay = document.getElementById('tab-hang-overlay');
  const ghostOverlay = document.getElementById('ghost-connecting-overlay');
  const onboardOverlay = document.getElementById('onboarding-overlay');
  const paletteOverlay = document.getElementById('cmd-palette-overlay');
  const vRail = document.getElementById('vertical-tab-rail');
  const ntpView = document.getElementById('ntp-view');

  sidePanel.style.top = topHeight + 'px';
  sidePanel.style.right = dtRight + 'px';
  const dtPanel = document.getElementById('devtools-panel');
  if (dtPanel) dtPanel.style.top = topHeight + 'px';
  httpsOverlay.style.top = topHeight + 'px';
  if (safeguardOverlay) safeguardOverlay.style.top = topHeight + 'px';
  if (dangerOverlay) dangerOverlay.style.top = topHeight + 'px';
  if (hangOverlay) hangOverlay.style.top = topHeight + 'px';
  if (onboardOverlay) onboardOverlay.style.top = topHeight + 'px';
  if (ghostOverlay) {
    ghostOverlay.style.top = topHeight + 'px';
    ghostOverlay.classList.toggle('hidden', !ghostBlocking);
  }
  paletteOverlay.style.top = topHeight + 'px';
  vRail.style.top = topHeight + 'px';
  vRail.classList.toggle('hidden', !verticalOn);

  ntpView.style.top = topHeight + 'px';
  ntpView.style.left = left + 'px';
  ntpView.style.right = totalRight + 'px';
  const hubView = document.getElementById('hub-view');
  if (hubView) {
    hubView.style.top = topHeight + 'px';
    hubView.style.left = left + 'px';
    hubView.style.right = totalRight + 'px';
  }

  syncChromeMetrics(force);

  const key = `${left}|${topHeight.toFixed(3)}|${right}|${overlayOpen}`;
  if (!force && key === lastInsetsKey) return;
  lastInsetsKey = key;
  invoke('set_layout_insets', { left, top: topHeight, right, overlayOpen });
}

function setMaximizedState(isMax) {
  document.body.classList.toggle('maximized', isMax);
  const btnMax = document.getElementById('btn-win-max');
  if (btnMax) {
    btnMax.title = isMax ? 'Restore' : 'Maximize';
    btnMax.setAttribute('aria-label', isMax ? 'Restore' : 'Maximize');
    btnMax.classList.remove('win-hover', 'win-active');
  }
  syncLayoutInsets(true);
}

// --- New Tab Page (Zero-RAM, Minute-Aligned Clock) ---

function updateNtpClock() {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, '0');
  const mm = String(now.getMinutes()).padStart(2, '0');
  const clk = document.getElementById('ntp-clock');
  const dt = document.getElementById('ntp-date');
  if (clk) clk.textContent = `${hh}:${mm}`;
  if (dt) {
    const ul = uiLang();
    dt.textContent = now.toLocaleDateString(ul === 'en' ? undefined : ul === 'zh' ? 'zh-CN' : ul, {
      weekday: 'long',
      month: 'long',
      day: 'numeric',
    });
  }
  if (ntpClockTimer) clearTimeout(ntpClockTimer);
  // Schedule next update cleanly on the next minute boundary (zero 1s polling!)
  const msToNextMin = (60 - now.getSeconds()) * 1000 - now.getMilliseconds() + 50;
  ntpClockTimer = setTimeout(updateNtpClock, Math.max(1000, msToNextMin));
}

let ntpGridKey = '';
function moonMiddleOpensBackground() {
  return typeof moonMiddleBackground === 'function' ? moonMiddleBackground() : true;
}
function moonOpenLibraryUrl(url, mode) {
  if (!url) return;
  if (mode === 'bg') {
    invoke('open_tab_background', { url, incognito: false }).then(applySnapshot).then(() => showToast(tr('Opened in background'))).catch((e) => showToast(String(e)));
  } else if (mode === 'new') {
    invoke('create_tab', { url, incognito: false }).then(applySnapshot).catch((e) => showToast(String(e)));
  } else {
    invoke('navigate', { input: url }).then(applySnapshot).catch((e) => showToast(String(e)));
  }
}
function moonBindLibraryKeys(container, itemSelector) {
  if (!container) return;
  const items = () => [...container.querySelectorAll(itemSelector)];
  items().forEach((el) => {
    el.tabIndex = 0;
    el.setAttribute('role', 'button');
  });
  if (container.dataset.keysBound === '1') return;
  container.dataset.keysBound = '1';
  container.addEventListener('keydown', (e) => {
    const list = items();
    if (!list.length) return;
    const active = document.activeElement;
    const current = list.findIndex((el) => el === active || el.contains(active));
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = current < 0
        ? (e.key === 'ArrowDown' ? 0 : list.length - 1)
        : (current + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length;
      list.forEach((el, i) => el.classList.toggle('selected', i === next));
      list[next].focus();
      list[next].scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' && current >= 0) {
      e.preventDefault();
      const mode = (e.ctrlKey || e.metaKey) ? (moonMiddleOpensBackground() ? 'bg' : 'new') : 'here';
      const url = list[current].dataset.url;
      if (url) moonOpenLibraryUrl(url, mode);
      else list[current].click();
    }
  });
}

function renderNtp() {
  const tab = activeTab();
  const ntpView = document.getElementById('ntp-view');
  const isNtp = Boolean(tab && tab.url === 'moon://newtab' && !snapshot.secondary_tab_id);
  ntpView.classList.toggle('hidden', !isNtp);
  if (!isNtp) {
    // Destroy idle NTP DOM & clock timer when browsing web pages to save RAM
    if (ntpClockTimer) {
      clearTimeout(ntpClockTimer);
      ntpClockTimer = null;
    }
    const grid = document.getElementById('ntp-sd-grid');
    if (grid && grid.childElementCount > 0) grid.innerHTML = '';
    ntpGridKey = '';
    return;
  }

  updateNtpClock();
  const grid = document.getElementById('ntp-sd-grid');
  const items = (snapshot && snapshot.speed_dial) || [];
  const gridKey = JSON.stringify([typeof uiLang === 'function' ? uiLang() : 'en', items.map((item) => [item.id, item.title, item.url])]);
  if (gridKey === ntpGridKey && grid.childElementCount > 0) {
    applyNtpCustomization();
    return;
  }
  ntpGridKey = gridKey;
  grid.innerHTML = '';
  for (const item of items) {
    const tile = document.createElement('div');
    tile.className = 'sd-tile';
    const letter = (item.title || item.url || '?').replace(/^https?:\/\/(www\.)?/i, '').charAt(0).toUpperCase() || '☾';
    tile.innerHTML = `
      <button class="sd-del" title="Remove">✕</button>
      <div class="sd-icon"><span class="fav-fallback">${escapeHtml(letter)}</span></div>
      <div class="sd-label">${escapeHtml(item.title)}</div>
    `;
    if (typeof moonLoadFavicon === 'function') {
      moonLoadFavicon(item.url, tile.querySelector('.sd-icon'));
    }
    tile.dataset.url = item.url;
    tile.tabIndex = 0;
    tile.addEventListener('click', (e) => {
      if (e.target.closest('.sd-del')) return;
      playUiSound('click');
      moonOpenLibraryUrl(item.url, moonOpenMode(e, moonMiddleOpensBackground()));
    });
    tile.addEventListener('auxclick', (e) => {
      if (e.button !== 1 || e.target.closest('.sd-del')) return;
      e.preventDefault();
      moonOpenLibraryUrl(item.url, moonOpenMode(e, moonMiddleOpensBackground()));
    });
    tile.addEventListener('mousedown', (e) => { if (e.button === 1) e.preventDefault(); });
    tile.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter') return;
      e.preventDefault();
      moonOpenLibraryUrl(item.url, (e.ctrlKey || e.metaKey) ? (moonMiddleOpensBackground() ? 'bg' : 'new') : 'here');
    });
    tile.querySelector('.sd-del').addEventListener('click', (e) => {
      e.stopPropagation();
      invoke('remove_speed_dial', { id: item.id }).then(applySnapshot);
    });
    grid.appendChild(tile);
  }

  // "+ Add" tile
  const addTile = document.createElement('div');
  addTile.className = 'sd-tile';
  addTile.innerHTML = `
    <div class="sd-icon">+</div>
    <div class="sd-label">${escapeHtml(tr('Add Shortcut'))}</div>
  `;
  addTile.addEventListener('click', () => {
    document.getElementById('ntp-add-box').classList.remove('hidden');
    document.getElementById('ntp-add-title').focus();
  });
  grid.appendChild(addTile);
  applyNtpCustomization();
}

// --- Tab Rendering (Horizontal & Vertical, Groups, Pinned, Audio/Mute, Optional Hover Preview) ---

function handleTabContextAction(tabId, action) {
  if (!action) return;
  if (action === 'pin') {
    invoke('toggle_pin_tab', { tabId }).then(applySnapshot);
  } else if (action === 'mute') {
    invoke('toggle_mute_tab', { tabId }).then(applySnapshot);
  } else if (action === 'split') {
    invoke('toggle_split_screen', { tabId }).then(applySnapshot);
  } else if (action === 'duplicate') {
    playUiSound('new_tab');
    invoke('duplicate_tab', { tabId }).then(applySnapshot);
  } else if (action.startsWith('group:')) {
    const preset = action.slice(6);
    invoke('assign_tab_group', { tabId, preset }).then(applySnapshot);
  } else if (action.startsWith('group_id:')) {
    const groupId = action.slice(9);
    invoke('assign_tab_to_group_id', { tabId, groupId }).then(applySnapshot);
  } else if (action === 'group_new') {
    moonAskText(tr('New tab group name:'), 'Research').then((name) => {
      if (!name || !name.trim()) return;
      const colors = ['#7c8cff', '#fa1e4e', '#00e5c0', '#f5b942', '#a855f7', '#3b82f6'];
      const color = colors[(snapshot?.tab_groups?.length || 0) % colors.length];
      invoke('create_custom_tab_group', { tabId, name: name.trim(), color }).then(applySnapshot);
    });
  } else if (action.startsWith('ws:')) {
    const workspaceId = action.slice(3);
    invoke('move_tab_to_workspace', { tabId, workspaceId }).then(applySnapshot);
  } else if (action === 'sleep') {
    invoke('sleep_tab_by_id', { tabId });
    showToast(tr('Tab put to sleep'));
  } else if (action === 'close') {
    playUiSound('close_tab');
    invoke('close_tab', { tabId }).then(applySnapshot);
  } else if (action === 'close_others') {
    invoke('close_other_tabs', { tabId }).then(applySnapshot);
  } else if (action === 'close_right') {
    invoke('close_tabs_to_the_right', { tabId }).then(applySnapshot);
  } else if (action === 'detach') {
    invoke('detach_tab', { tabId, screenX: window.screenX + 160, screenY: window.screenY + 90 })
      .then(applySnapshot).catch(e => showToast(String(e)));
  } else if (action === 'open_settings_hubs') {
    openSettingsPage('hubs');
  }
}

function showHoverPreview(t) {
  if (!snapshot || !snapshot.settings || !snapshot.settings.tab_hover_previews) return;
  const bar = document.getElementById('tab-hover-preview');
  const status = t.incognito ? 'Private' : (t.sleeping ? 'Sleeping' : (t.muted ? 'Muted' : 'Live'));
  bar.innerHTML = `<strong>${escapeHtml(t.title || 'Tab')}</strong> <span>— ${escapeHtml(t.url)}</span> <span>[${status} · 🛡 ${t.blocked_count || 0}]</span>`;
  bar.classList.remove('hidden');
  syncLayoutInsets();
}

function hideHoverPreview() {
  const bar = document.getElementById('tab-hover-preview');
  if (!bar.classList.contains('hidden')) {
    bar.classList.add('hidden');
    syncLayoutInsets();
  }
}

function buildTabElement(t, groupMap, isVertical) {
  const div = document.createElement('div');
  const grp = t.group_id ? groupMap.get(t.group_id) : null;
  const isActive = t.id === snapshot.active_tab_id;
  const isSplitPartner = snapshot.secondary_tab_id && t.id === snapshot.secondary_tab_id;
  const isHub = isHubUrl(t.url);

  div.className = (isVertical ? 'vtab-item' : 'tab-item')
    + (isActive ? ' active' : '')
    + (isSplitPartner ? ' split-partner' : '')
    + (t.incognito ? ' incognito' : '')
    + (t.sleeping ? ' sleeping' : '')
    + (isHub ? ' hub-tab' : '')
    + (!isVertical && (t.pinned || isHub) ? ' pinned' : '');
  div.dataset.tabId = t.id;
  div.setAttribute('role', 'tab');
  div.setAttribute('tabindex', isActive ? '0' : '-1');
  div.setAttribute('aria-selected', isActive ? 'true' : 'false');
  div.setAttribute('aria-label', `${t.title || t.url || 'New Tab'}${isHub ? ', locked page' : ''}${t.sleeping ? ', sleeping' : ''}${t.muted ? ', muted' : ''}`);
  // The tab label is already visible. A native title tooltip opens over the tab menu.
  div.removeAttribute('title');

  let badge = '';
  const isGhost = Boolean(snapshot && snapshot.is_ghost_window);
  if (isGhost) badge = '';
  else if (t.incognito) badge = '🕶';
  else if (t.sleeping) badge = '🌙';
  else if (t.loading) badge = '◌';
  else if (t.url === 'moon://gaming') badge = '🎮';
  else if (t.url === 'moon://ai') badge = '🤖';
    else if (t.url === 'moon://movies') badge = '🎬';
  else if (t.url === 'moon://settings') badge = '⚙';
  else if (t.url === 'moon://whatsnew') badge = '✨';
  else if (t.url === 'moon://bookmarks') badge = '★';
  const ghostPill = isGhost ? '<span class="tab-ghost-pill">GHOST</span>' : '';

  const showAudioInd = !snapshot || !snapshot.settings || snapshot.settings.show_tab_audio_indicators !== false;
  const audioHtml = (showAudioInd && (t.playing_audio || t.muted))
    ? `<button class="tab-audio-btn" title="${t.muted ? 'Unmute tab' : 'Mute tab'}">${t.muted ? '🔇' : '🔊'}</button>`
    : '';

  const pinLetter = (t.title || t.url || 'M').replace(/^https?:\/\/(www\.)?/i, '').charAt(0).toUpperCase() || '☾';

  if (!isVertical && t.pinned) {
    div.innerHTML = `
      ${ghostPill || (badge ? `<span class="tab-badge">${badge}</span>` : `<span class="tab-pin-letter">${escapeHtml(pinLetter)}</span>`)}
      ${audioHtml}
      ${grp ? `<span class="tab-group-bar" style="background:${escapeHtml(grp.color)};"></span>` : ''}
    `;
  } else {
    div.innerHTML = `
      ${grp && isVertical ? `<span class="swatch-dot" style="background:${escapeHtml(grp.color)};flex-shrink:0;"></span>` : ''}
      ${t.pinned && isVertical ? '<span class="tab-badge">📌</span>' : ''}
      ${ghostPill}
      ${badge ? `<span class="tab-badge">${badge}</span>` : ''}
      ${(() => {
        if (!t.container_id || snapshot.is_ghost_window) return '';
        const ct = (snapshot.containers || []).find(c => c.id === t.container_id);
        return ct ? '<span class="swatch-dot" style="background:' + escapeHtml(ct.color) + ';flex-shrink:0;" title="' + escapeHtml(ct.name) + '"></span>' : '';
      })()}
      <span class="tab-title">${escapeHtml(t.title || t.url || (isGhost ? 'Ghost Tab' : 'New Tab'))}</span>
      ${audioHtml}
      ${isHub ? '' : '<button class="tab-close" title="Close tab">✕</button>'}
      ${grp && !isVertical ? `<span class="tab-group-bar" style="background:${escapeHtml(grp.color)};"></span>` : ''}
      ${(() => {
        if (!t.container_id || snapshot.is_ghost_window) return '';
        const ct = (snapshot.containers || []).find(c => c.id === t.container_id);
        return ct ? '<span class="tab-container-bar" style="background:' + escapeHtml(ct.color) + ';"></span>' : '';
      })()}
    `;
  }

  div.addEventListener('click', (e) => {
    if (e.target.closest('.tab-close') || e.target.closest('.tab-audio-btn')) return;
    playUiSound('switch');
    pendingHttpsWarning = null;
    pendingSafeGuardWarning = null;
    pendingTabHang = null;
    document.getElementById('https-overlay').classList.add('hidden');
    document.getElementById('safeguard-overlay').classList.add('hidden');
    const ho = document.getElementById('tab-hang-overlay');
    if (ho) ho.classList.add('hidden');
    invoke('switch_tab', { tabId: t.id }).then(applySnapshot);
  });

  div.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      invoke('switch_tab', { tabId: t.id }).then(applySnapshot);
    } else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
      e.preventDefault();
      switchTabByOffset(1);
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
      e.preventDefault();
      switchTabByOffset(-1);
    } else if (e.key === 'Delete' && !t.pinned && !isHub) {
      e.preventDefault();
      invoke('close_tab', { tabId: t.id }).then(applySnapshot);
    }
  });

  div.addEventListener('auxclick', (e) => {
    if (e.button === 1 && !t.pinned && !isHub) {
      e.preventDefault();
      playUiSound('close_tab');
      invoke('close_tab', { tabId: t.id }).then(applySnapshot);
    }
  });

  div.addEventListener('contextmenu', async (e) => {
    e.preventDefault();
    tabContextMenuOpen = true;
    document.querySelectorAll('.tab-item, .vtab-item').forEach((el) => {
      el.removeAttribute('title');
      el.removeAttribute('aria-label');
    });
    try {
      if (typeof moonShowTabMenu === 'function') {
        await moonShowTabMenu(t, e.clientX, e.clientY + 16);
        return;
      }
      const act = await invoke('show_tab_context_menu', { tabId: t.id, x: e.clientX, y: e.clientY + 16 });
      handleTabContextAction(t.id, act);
    } finally {
      tabContextMenuOpen = false;
      lastTabStripKey = '';
      if (snapshot) renderChrome();
    }
  });

  if (snapshot.settings && snapshot.settings.tab_hover_previews) {
    div.addEventListener('mouseenter', () => showHoverPreview(t));
    div.addEventListener('mouseleave', hideHoverPreview);
  }

  const audioBtn = div.querySelector('.tab-audio-btn');
  if (audioBtn) {
    audioBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      invoke('toggle_mute_tab', { tabId: t.id }).then(applySnapshot);
    });
    audioBtn.addEventListener('contextmenu', async (e) => {
      e.preventDefault();
      e.stopPropagation();
      try {
        const [devs, cur] = await Promise.all([
          invoke('list_audio_outputs'),
          invoke('get_tab_audio_output', { tabId: t.id }),
        ]);
        const items = [
          { id: '__default__', label: (cur ? '   ' : '✓ ') + (typeof tr === 'function' ? tr('Default (follow browser setting)') : 'Default (follow browser setting)') },
          ...(devs || []).map(d => ({ id: 'dev:' + d.id, label: (cur === d.id ? '✓ ' : '   ') + d.name })),
        ];
        const chosen = await invoke('show_tree_menu', { x: e.clientX, y: e.clientY, items });
        if (!chosen) return;
        const dev = chosen === '__default__' ? '' : chosen.slice(4);
        await invoke('set_tab_audio_output', { tabId: t.id, device: dev });
        await announceAudioOutput(t.id, dev, dev);
      } catch (_) {}
    });
  }

  if (typeof attachTabDrag === 'function') attachTabDrag(div, t, isVertical);

  const closeBtn = div.querySelector('.tab-close');
  if (closeBtn) {
    closeBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      playUiSound('close_tab');
      invoke('close_tab', { tabId: t.id }).then(applySnapshot);
    });
  }

  return div;
}

// Tabs seen in the last render, per strip: a new or newly active tab is scrolled into view, so
// tabs opened while the strip is full never end up hidden past its edge.
const stripSeen = new WeakMap();
function revealTabs(container, isVertical, scrollPos) {
  if (isVertical) container.scrollTop = scrollPos; else container.scrollLeft = scrollPos;
  const els = [...container.querySelectorAll('[data-tab-id]')];
  const ids = new Set(els.map(e => e.dataset.tabId));
  const prev = stripSeen.get(container);
  const active = snapshot.active_tab_id;
  stripSeen.set(container, { ids, active });
  const box = container.getBoundingClientRect();
  const show = (el) => {
    const r = el.getBoundingClientRect();
    if (isVertical) {
      if (r.top < box.top) container.scrollTop -= box.top - r.top;
      else if (r.bottom > box.bottom) container.scrollTop += r.bottom - box.bottom;
    } else if (r.left < box.left) container.scrollLeft -= box.left - r.left;
    else if (r.right > box.right) container.scrollLeft += r.right - box.right;
  };
  if (!prev || prev.active !== active) {
    const el = els.find(e => e.dataset.tabId === active);
    if (el) show(el);
  } else {
    const added = els.filter(e => !prev.ids.has(e.dataset.tabId));
    if (added.length) show(added[added.length - 1]);
  }
  if (!isVertical) updateStripFade(container);
}
function updateStripFade(strip) {
  const max = strip.scrollWidth - strip.clientWidth;
  strip.classList.toggle('more-left', strip.scrollLeft > 1);
  strip.classList.toggle('more-right', strip.scrollLeft < max - 1);
}
{
  const strip = document.getElementById('tabs-list');
  if (strip) {
    strip.addEventListener('wheel', (e) => {
      const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      if (!d || strip.scrollWidth <= strip.clientWidth) return;
      e.preventDefault();
      strip.scrollLeft += d;
    }, { passive: false });
    strip.addEventListener('scroll', () => updateStripFade(strip), { passive: true });
    window.addEventListener('resize', () => updateStripFade(strip), { passive: true });
  }
}

let lastTabStripKey = '';

function tabStripKey() {
  if (!snapshot) return '';
  const groups = (snapshot.tab_groups || []).map(g => `${g.id}:${g.name}:${g.color}:${g.collapsed ? 1 : 0}`).join(',');
  const tabs = (snapshot.tabs || []).map(t => [
    t.id, t.title || '', t.url || '', t.loading ? 1 : 0, t.sleeping ? 1 : 0, t.pinned ? 1 : 0,
    t.muted ? 1 : 0, t.playing_audio ? 1 : 0, t.group_id || '', t.container_id || '',
    t.incognito ? 1 : 0, t.workspace_id || '', t.blocked_count || 0
  ].join('\t')).join('\n');
  return [
    snapshot.active_tab_id || '',
    snapshot.secondary_tab_id || '',
    snapshot.active_workspace_id || '',
    snapshot.settings && snapshot.settings.vertical_tabs ? 1 : 0,
    snapshot.settings && snapshot.settings.ui_language || '',
    snapshot.settings && snapshot.settings.show_tab_audio_indicators === false ? 0 : 1,
    snapshot.is_ghost_window ? 1 : 0,
    groups,
    tabs
  ].join('|');
}

function renderTabsInto(container, isVertical) {
  const scrollPos = isVertical ? container.scrollTop : container.scrollLeft;
  container.innerHTML = '';
  const groupMap = new Map((snapshot.tab_groups || []).map(g => [g.id, g]));
  const renderedGroups = new Set();
  const activeWs = snapshot.active_workspace_id || 'general';
  const visibleTabs = snapshot.is_ghost_window
    ? snapshot.tabs
    : snapshot.tabs.filter(t => (t.workspace_id || 'general') === activeWs);

  for (const t of visibleTabs) {
    const grp = t.group_id ? groupMap.get(t.group_id) : null;
    if (grp && !renderedGroups.has(grp.id)) {
      renderedGroups.add(grp.id);
      const pill = document.createElement('button');
      pill.className = 'group-pill' + (grp.collapsed ? ' collapsed' : '');
      pill.style.background = grp.color;
      const count = visibleTabs.filter(x => x.group_id === grp.id).length;
      const chev = grp.collapsed ? '▸' : '▾';
      pill.textContent = chev + ' ' + grp.name + ' (' + count + ')';
      pill.title = tr('Click to collapse or expand tab group');
      pill.setAttribute('aria-label', grp.name);
      pill.addEventListener('click', () => {
        invoke('toggle_tab_group_collapse', { groupId: grp.id }).then(applySnapshot);
      });
      pill.addEventListener('contextmenu', async (e) => {
        e.preventDefault();
        e.stopPropagation();
        if (typeof moonOpenChoice !== 'function') return;
        const act = await moonOpenChoice([
          { label: tr('Rename tab group'), action: 'rename' },
          { label: grp.collapsed ? tr('Expand tab group') : tr('Collapse tab group'), action: 'toggle' },
        ], e.clientX, e.clientY);
        if (act === 'toggle') {
          invoke('toggle_tab_group_collapse', { groupId: grp.id }).then(applySnapshot);
        } else if (act === 'rename') {
          const name = await moonAskText(tr('Rename tab group:'), grp.name);
          if (!name || !name.trim()) return;
          invoke('rename_tab_group', { groupId: grp.id, name: name.trim(), color: null }).then(applySnapshot);
        }
      });
      container.appendChild(pill);
    }
    // Hide non-active tabs inside collapsed groups
    if (grp && grp.collapsed && t.id !== snapshot.active_tab_id && t.id !== snapshot.secondary_tab_id) {
      continue;
    }
    container.appendChild(buildTabElement(t, groupMap, isVertical));
  }
  revealTabs(container, isVertical, scrollPos);
}

// --- Rendering Chrome ---

let startupNetState = null;
function captureStartupNetState(s) {
  if (startupNetState || !s) return;
  startupNetState = {
    doh_provider: s.doh_provider || 'off',
    custom_dns_url: (s.custom_dns_url || '').trim(),
    proxy_mode: s.proxy_mode || 'off',
    proxy_scheme: s.proxy_scheme || 'socks5',
    proxy_host: (s.proxy_host || '').trim(),
    proxy_port: Number(s.proxy_port || 0),
    proxy_bypass_list: (s.proxy_bypass_list || '').trim(),
  };
}

function renderNetStatusPill() {
  const pill = document.getElementById('net-status-pill');
  if (!pill || !snapshot || !snapshot.settings) return;
  if (snapshot.is_ghost_window) {
    pill.classList.add('hidden');
    return;
  }
  const s = snapshot.settings;
  const dnsOn = Boolean(s.doh_provider && s.doh_provider !== 'off' && (s.doh_provider !== 'custom' || (s.custom_dns_url || '').trim()));
  const vpnOn = Boolean(s.proxy_mode && s.proxy_mode !== 'off' && Number(s.proxy_port || 0) > 0);
  if (!dnsOn && !vpnOn) {
    pill.classList.add('hidden');
    return;
  }
  const parts = [];
  if (vpnOn) parts.push(tr('VPN'));
  if (dnsOn) parts.push(tr('DNS'));
  pill.textContent = '🔒 ' + parts.join(' · ');
  pill.title = tr('Active network privacy — click to configure Custom DNS or VPN/Proxy');
  pill.classList.remove('hidden');
}

function renderChrome() {
  if (!snapshot) return;
  captureStartupNetState(snapshot.settings);
  applyThemeFromSettings(snapshot.settings);
  renderNetStatusPill();

  const tab = activeTab();
  if (!tabDragActive) {
    const stripKey = tabStripKey();
    if (stripKey !== lastTabStripKey) {
      lastTabStripKey = stripKey;
      renderTabsInto(document.getElementById('tabs-list'), false);
      if (snapshot.settings.vertical_tabs) {
        renderTabsInto(document.getElementById('vrail-tabs'), true);
      }
    }
  }

  const omnibox = document.getElementById('omnibox');
  if (tab) {
    document.getElementById('btn-back').disabled = !tab.can_go_back;
    document.getElementById('btn-forward').disabled = !tab.can_go_forward;
    document.getElementById('btn-reload').textContent = tab.loading ? '✕' : '↻';
    document.getElementById('btn-reload').title = tab.loading ? 'Stop' : 'Reload (Ctrl+R)';

    const onHub = isHubUrl(tab.url);
    if (onHub) {
      document.getElementById('btn-back').disabled = true;
      document.getElementById('btn-forward').disabled = true;
    }
    if (document.activeElement !== omnibox) {
      omnibox.value = tab.url === 'moon://newtab' ? '' : (tab.url || '');
    }
    omnibox.placeholder = onHub
      ? tr('Search or enter URL (opens in a new tab)...')
      : tr('Search or enter URL...');

    const sec = document.getElementById('security-icon');
    if (tab.incognito) {
      sec.textContent = '🕶';
      sec.title = 'Private tab (never persists anything)';
    } else if (tab.url === 'moon://gaming') {
      sec.textContent = '🎮';
      sec.title = tr('Locked Hub Page — typing a URL opens a new tab');
    } else if (tab.url === 'moon://ai') {
      sec.textContent = '🤖';
      sec.title = tr('Locked Hub Page — typing a URL opens a new tab');
    } else if (tab.url === 'moon://movies') {
      sec.textContent = '🎬';
      sec.title = tr('Locked Hub Page — typing a URL opens a new tab');
    } else if (tab.url === 'moon://settings') {
      sec.textContent = '⚙';
      sec.title = tr('Settings');
    } else if (tab.url === 'moon://bookmarks') {
      sec.textContent = '★';
      sec.title = tr('Bookmark Manager');
    } else if ((tab.url || '').startsWith('https://')) {
      sec.textContent = '🔒';
      sec.title = 'Secure HTTPS connection';
    } else if ((tab.url || '').startsWith('http://')) {
      sec.textContent = '⚠';
      sec.title = 'Unencrypted HTTP connection';
    } else {
      sec.textContent = '☾';
      sec.title = 'MoonBrowser New Tab';
    }

    const wsBtn = document.getElementById('btn-workspace');
    const vWsBtn = document.getElementById('btn-vrail-ws');
    if (!snapshot.is_ghost_window && Array.isArray(snapshot.workspaces) && snapshot.workspaces.length > 0) {
      const curWs = snapshot.workspaces.find(w => w.id === (snapshot.active_workspace_id || 'general')) || snapshot.workspaces[0];
      const multi = snapshot.workspaces.length > 1;
      if (wsBtn) {
        wsBtn.classList.remove('hidden');
        wsBtn.innerHTML = '<span class="ws-dot" style="background:' + escapeHtml(curWs.color || '#7c8cff') + ';"></span>' + (multi ? '<span>' + escapeHtml(curWs.name) + '</span>' : '');
        wsBtn.title = tr('Workspaces') + ': ' + curWs.name;
      }
      if (vWsBtn) {
        vWsBtn.classList.remove('hidden');
        vWsBtn.innerHTML = '<span class="ws-dot" style="display:inline-block;background:' + escapeHtml(curWs.color || '#7c8cff') + ';margin-right:4px;"></span>' + escapeHtml(curWs.name);
        vWsBtn.title = tr('Workspaces') + ': ' + curWs.name;
      }
    } else {
      if (wsBtn) wsBtn.classList.add('hidden');
      if (vWsBtn) vWsBtn.classList.add('hidden');
    }

    const ctPill = document.getElementById('container-pill');
    if (ctPill) {
      const ct = (!snapshot.is_ghost_window && tab.container_id)
        ? (snapshot.containers || []).find(c => c.id === tab.container_id)
        : null;
      if (ct) {
        ctPill.classList.remove('hidden');
        ctPill.style.color = ct.color;
        ctPill.style.borderColor = ct.color;
        ctPill.textContent = (ct.icon ? ct.icon + ' ' : '') + ct.name;
        ctPill.title = tr('Container Tab') + ': ' + ct.name;
      } else {
        ctPill.classList.add('hidden');
      }
    }

    const readerBtn = document.getElementById('btn-reader-mode');
    if (readerBtn) {
      const isHttp = Boolean(tab.url && (tab.url.startsWith('http://') || tab.url.startsWith('https://')));
      readerBtn.classList.toggle('hidden', !isHttp);
    }

    const zoomBadge = document.getElementById('btn-zoom-badge');
    const zoomPct = Math.round((snapshot.active_site_zoom || 1.0) * 100);
    if (zoomPct !== 100) {
      zoomBadge.textContent = `${zoomPct}%`;
      zoomBadge.classList.remove('hidden');
    } else {
      zoomBadge.classList.add('hidden');
    }

    const isBm = snapshot.bookmarks.some(b => b.url === tab.url);
    const starBtn = document.getElementById('btn-bookmark-star');
    starBtn.textContent = isBm ? '★' : '☆';
    starBtn.classList.toggle('bookmarked', isBm);

    const shieldBtn = document.getElementById('btn-shield');
    const shieldOn = snapshot.active_site_adblock_enabled;
    shieldBtn.classList.toggle('shield-on', shieldOn);
    shieldBtn.classList.toggle('shield-off', !shieldOn);
    shieldBtn.title = `Moon Shield ${shieldOn ? 'UP' : 'DOWN'} (${tab.blocked_count || 0} blocked) — click to open Privacy Shield panel`;
    document.getElementById('shield-count').textContent = String(tab.blocked_count || 0);
  }

  document.getElementById('btn-split-screen').classList.toggle('active-btn', Boolean(snapshot.secondary_tab_id));

  // Bookmarks bar
  const bmBar = document.getElementById('bookmarks-bar');
  if (snapshot.settings.show_bookmarks_bar && snapshot.bookmarks.length > 0) {
    bmBar.classList.remove('hidden');
    renderBookmarksBarFeature(bmBar);
  } else {
    bmBar.classList.add('hidden');
    bmBarKey = '';
  }

  for (const name of ['control', 'bookmarks', 'history', 'downloads', 'vault', 'settings']) {
    const el = document.getElementById(`btn-panel-${name}`);
    if (el) el.classList.toggle('active-btn', name === 'settings' ? Boolean(tab && tab.url === 'moon://settings') : openPanel === name);
  }

  // Vault breach-alert badge on toolbar button
  const vBadge = document.getElementById('vault-breach-badge');
  const vBtn = document.getElementById('btn-panel-vault');
  const breachedCnt = (snapshot.vault_status && snapshot.vault_status.breached_entry_count) || 0;
  if (vBadge && vBtn) {
    if (breachedCnt > 0) {
      vBadge.textContent = breachedCnt > 9 ? '9+' : String(breachedCnt);
      vBadge.classList.remove('hidden');
      vBtn.title = `Password Vault — ${breachedCnt} breached password${breachedCnt > 1 ? 's' : ''} detected!`;
      vBtn.setAttribute('aria-label', `Password vault, ${breachedCnt} breached password alerts`);
    } else {
      vBadge.classList.add('hidden');
      vBtn.title = 'Password Vault';
      vBtn.setAttribute('aria-label', 'Password vault panel');
    }
  }

  renderNtp();
  renderInternalHub();
  updateDefaultBrowserBanner();
  updateCrashRecoveryBanner();
  if (snapshot.show_onboarding && !onboardingOpen) {
    openOnboardingWizard(1);
  }
  syncLayoutInsets();
  featureAfterRender();
}

function updateCrashRecoveryBanner() {
  const banner = document.getElementById('crash-recovery-banner');
  const txt = document.getElementById('crash-recovery-text');
  if (!banner || !txt || !snapshot) return;
  const rec = snapshot.crash_recovery;
  if (rec && !snapshot.is_ghost_window && rec.tab_count > 0) {
    const sample = (rec.preview_titles || []).slice(0, 2).join(', ');
    txt.textContent = `⚠ MoonBrowser closed unexpectedly — ${rec.tab_count} tab(s) saved locally${sample ? ` (${sample}${rec.tab_count > 2 ? ', ...' : ''})` : ''}. Zero telemetry sent.`;
    banner.classList.remove('hidden');
  } else {
    banner.classList.add('hidden');
  }
}

function updateDefaultBrowserBanner() {
  const banner = document.getElementById('default-browser-banner');
  if (!banner || !snapshot) return;
  const shouldShow = !snapshot.is_ghost_window
    && !onboardingOpen
    && !snapshot.show_onboarding
    && !snapshot.is_default_browser
    && !(snapshot.settings && snapshot.settings.default_browser_prompt_dismissed)
    && !defaultPromptDismissedSession;
  banner.classList.toggle('hidden', !shouldShow);
}

// --- First-Run 3-Screen Dark Onboarding & Data Import (lazy DOM, 0 idle RAM when closed) ---

async function openOnboardingWizard(step = 1, fromSettings = false) {
  onboardingOpen = true;
  onboardingStep = step;
  onboardingFromSettings = fromSettings;
  onboardingImportMsg = '';
  onboardingImportSummary = null;
  onboardingImportProgress = null;
  onboardingImporting = false;
  if (snapshot && snapshot.settings) {
    onboardingPreset = snapshot.settings.theme_preset || 'moon_purple';
    onboardingAccent = snapshot.settings.accent_color || '#7c8cff';
  }
  const ov = document.getElementById('onboarding-overlay');
  if (ov) ov.classList.remove('hidden');
  updateDefaultBrowserBanner();
  renderOnboarding();
  syncLayoutInsets(true);
}

async function closeOnboardingWizard(saveSettings = true) {
  onboardingOpen = false;
  onboardingSources = [];
  onboardingSourcesLoaded = false;
  onboardingSelectedIds.clear();
  onboardingImportSummary = null;
  onboardingImportProgress = null;
  onboardingImporting = false;
  invoke('clear_import_sources').catch(() => {}); // Release importer cache immediately
  const ov = document.getElementById('onboarding-overlay');
  if (ov) {
    ov.classList.add('hidden');
    ov.innerHTML = ''; // Destroy DOM completely for zero idle RAM
  }
  if (!onboardingFromSettings) {
    if (saveSettings) {
      const snap = await invoke('complete_onboarding', {
        themePreset: onboardingPreset,
        accentColor: onboardingAccent,
      });
      applySnapshot(snap);
      await applyOnboardingChoices();
    } else {
      const snap = await invoke('complete_onboarding', {
        themePreset: null,
        accentColor: null,
      });
      applySnapshot(snap);
      invoke('mark_whats_new_seen').catch(() => {});
      whatsNewChecked = true;
    }
  }
  onboardingFromSettings = false;
  syncLayoutInsets(true);
}

async function ensureOnboardingSourcesLoaded(force = false) {
  if (onboardingSourcesLoaded && !force) return;
  onboardingSourcesLoaded = true;
  try {
    onboardingSources = await invoke('detect_import_sources');
    // Pre-select up to 5 detected profiles by default for true 1-click import
    onboardingSelectedIds.clear();
    for (const s of onboardingSources.slice(0, 5)) {
      onboardingSelectedIds.add(s.id);
    }
  } catch (_) {
    onboardingSources = [];
  }
  if (onboardingOpen && onboardingStep === 2) renderOnboarding();
}

// Inline brand icons rendered ONLY on the Import screen
function importBrowserIconSvg(key) {
  const colors = {
    chrome: '#4285F4',
    edge: '#0078D7',
    brave: '#FB542B',
    opera: '#FF1B2D',
    operagx: '#FA1E4E',
    vivaldi: '#EF3939',
    firefox: '#FF7139',
    librewolf: '#00ACFF',
    waterfox: '#00AEF0',
    zen: '#A855F7',
    chromium: '#4587F3',
    arc: '#7C8CFF',
  };
  const c = colors[key] || '#7c8cff';
  const letter = (key || 'b').slice(0, 1).toUpperCase();
  return `<svg width="24" height="24" viewBox="0 0 24 24" aria-hidden="true" style="flex-shrink:0;">
    <circle cx="12" cy="12" r="10.5" fill="${c}" fill-opacity="0.18" stroke="${c}" stroke-width="1.6"/>
    <text x="12" y="16" text-anchor="middle" fill="${c}" font-size="11" font-weight="700" font-family="Segoe UI, sans-serif">${escapeHtml(letter)}</text>
  </svg>`;
}

function renderOnboarding() {
  const ov = document.getElementById('onboarding-overlay');
  if (!ov || !onboardingOpen) return;

  const dots = [1, 2, 3, 4].map(n => `<span class="onboard-dot ${n <= onboardingStep ? 'active' : ''}"></span>`).join('');

  if (onboardingStep === 1) {
    ov.innerHTML = `
      <div class="onboard-card">
        <div class="onboard-steps">
          <div class="onboard-dots">${dots}</div>
          <span class="muted">Step 1 of 4</span>
        </div>
        <div class="onboard-hero">
          <div class="onboard-crest">☾</div>
          <div>
            <h2>Welcome to MoonBrowser</h2>
            <p>Ultra-light, dark, and private by default — built to stay fast and out of your way.</p>
          </div>
        </div>
        <div class="onboard-grid">
          <div class="onboard-pill">
            <strong>⚡ Featherweight</strong>
            <span>Low idle RAM, automatic tab sleeping, and zero background bloat.</span>
          </div>
          <div class="onboard-pill">
            <strong>🛡 Moon Shield &amp; SafeGuard</strong>
            <span>Blocks ads, trackers, fingerprinting, phishing, and revoked certificates locally.</span>
          </div>
          <div class="onboard-pill">
            <strong>🔑 Local Encrypted Vault</strong>
            <span>AES-256-GCM + Argon2id passwords on your device only — zero cloud sync.</span>
          </div>
        </div>
        <div class="onboard-footer">
          <button id="ob-skip-all" class="btn-ghost btn-sm">Skip Setup</button>
          <button id="ob-next-1" class="btn-primary">Get Started →</button>
        </div>
      </div>
    `;
    document.getElementById('ob-skip-all').addEventListener('click', () => closeOnboardingWizard(false));
    document.getElementById('ob-next-1').addEventListener('click', () => {
      onboardingStep = 2;
      renderOnboarding();
      ensureOnboardingSourcesLoaded();
    });
    return;
  }

  if (onboardingStep === 2) {
    const vSt = (snapshot && snapshot.vault_status) || { initialized: false, unlocked: false };
    const maxSel = 5;
    const atLimit = onboardingSelectedIds.size >= maxSel;

    const srcHtml = !onboardingSourcesLoaded
      ? '<p class="muted">Detecting installed browsers and profiles...</p>'
      : onboardingSources.length === 0
        ? '<p class="muted">No other browser profiles detected automatically. You can import bookmarks or passwords from a file below.</p>'
        : onboardingSources.map(s => {
            const checked = onboardingSelectedIds.has(s.id);
            const disabled = onboardingImporting || (!checked && atLimit);
            const av = s.available || {};
            const tags = [];
            if (av.bookmarks) tags.push('Bookmarks');
            if (av.history) tags.push('History');
            if (av.passwords) tags.push('Passwords');
            if (av.tabs) tags.push('Tabs');
            if (av.autofill) tags.push('Autofill');
            if (av.search_engines) tags.push('Search');
            return `
              <label class="list-item" style="display:flex;align-items:center;gap:10px;cursor:${disabled ? 'not-allowed' : 'pointer'};opacity:${disabled && !checked ? '0.52' : '1'};">
                <input type="checkbox" class="ob-src-chk" data-id="${escapeHtml(s.id)}" ${checked ? 'checked' : ''} ${disabled ? 'disabled' : ''} />
                ${importBrowserIconSvg(s.browser_key)}
                <div style="min-width:0;flex:1;">
                  <div class="list-item-title">${escapeHtml(s.browser_name)} <span class="muted" style="font-weight:400;">· ${escapeHtml(s.profile_name)}</span></div>
                  <div class="list-item-sub">${escapeHtml(tags.join(' · ') || 'Local profile')}</div>
                </div>
              </label>
            `;
          }).join('');

    const optRow = (key, label, hint) => `
      <label style="display:flex;align-items:center;gap:6px;font-size:12.5px;cursor:pointer;">
        <input type="checkbox" class="ob-opt-chk" data-key="${key}" ${onboardingImportOpts[key] ? 'checked' : ''} ${onboardingImporting ? 'disabled' : ''} />
        <span>${label}${hint ? ` <span class="muted" style="font-size:11px;">(${hint})</span>` : ''}</span>
      </label>
    `;

    const vaultNotice = onboardingImportOpts.passwords && !vSt.unlocked
      ? `
        <div class="row" style="gap:6px;margin-top:8px;padding-top:8px;border-top:1px solid var(--border);">
          <input id="ob-vault-pw" type="password" placeholder="${vSt.initialized ? 'Master password to unlock vault for password import' : 'Create vault master password (min 8 chars) to store imported passwords'}" style="flex:1;" />
          <button id="ob-vault-unlock" class="btn-secondary btn-sm">${vSt.initialized ? 'Unlock Vault' : 'Create Vault'}</button>
        </div>
      `
      : '';

    const progressHtml = onboardingImporting && onboardingImportProgress
      ? `
        <div class="card" style="padding:10px 12px;">
          <div class="row-between" style="font-size:12px;margin-bottom:6px;">
            <span>Importing <strong>${escapeHtml(onboardingImportProgress.browser_name)}</strong> (${onboardingImportProgress.current_index}/${onboardingImportProgress.total_browsers}) — ${escapeHtml(onboardingImportProgress.step)}</span>
            <span>${onboardingImportProgress.percent}%</span>
          </div>
          <div style="height:6px;border-radius:999px;background:var(--surface-2);overflow:hidden;">
            <div style="height:100%;width:${onboardingImportProgress.percent}%;background:var(--accent);transition:width 0.15s ease;"></div>
          </div>
        </div>
      `
      : '';

    let summaryHtml = '';
    if (onboardingImportSummary) {
      const sm = onboardingImportSummary;
      const v20Browsers = (sm.per_browser || []).filter(b => b.v20_locked_passwords > 0);
      const lockedBrowsers = (sm.per_browser || []).filter(b => b.locked_files && b.locked_files.length > 0);
      const ffNeedsPw = (sm.per_browser || []).some(b => b.needs_firefox_primary_password);
      const vaultSkipped = (sm.per_browser || []).reduce((acc, b) => acc + (b.vault_locked_skipped_passwords || 0), 0);

      summaryHtml = `
        <div class="card" style="border-color:rgba(58,210,159,0.45);">
          <strong style="color:var(--ok);">Import Complete</strong>
          <div style="display:flex;flex-wrap:wrap;gap:6px;margin-top:6px;font-size:12px;">
            <span class="pill">Bookmarks: ${sm.bookmarks}</span>
            <span class="pill">History: ${sm.history}</span>
            <span class="pill">Passwords: ${sm.passwords}</span>
            <span class="pill">Tabs: ${sm.tabs}</span>
            <span class="pill">Autofill: ${sm.autofill}</span>
            <span class="pill">Search: ${sm.search_engines}</span>
            ${sm.cookies > 0 ? `<span class="pill">Cookies: ${sm.cookies}</span>` : ''}
            ${sm.duplicates_skipped > 0 ? `<span class="pill muted">${sm.duplicates_skipped} duplicates skipped</span>` : ''}
          </div>
          ${(sm.per_browser || []).map(b => `
            <div class="muted" style="font-size:11.5px;margin-top:4px;">
              <strong>${escapeHtml(b.browser_name)}</strong> (${escapeHtml(b.profile_name)}): ${b.bookmarks} bm · ${b.history} hist · ${b.passwords} pw · ${b.tabs} tabs · ${b.autofill} autofill · ${b.search_engines} search
              ${b.v20_locked_passwords > 0 ? ` · <span style="color:#f5b942;">${b.v20_locked_passwords} app-bound pw (use CSV below)</span>` : ''}
            </div>
          `).join('')}
          ${vaultSkipped > 0 ? `<div style="color:#f5b942;font-size:12px;margin-top:6px;">${vaultSkipped} decrypted password(s) were skipped because your local vault is locked. Unlock or create your vault above and click Import again.</div>` : ''}
          ${lockedBrowsers.length > 0 ? `
            <div style="color:#f5b942;font-size:12px;margin-top:6px;">
              Some databases were locked (${lockedBrowsers.map(b => escapeHtml(b.browser_name + ': ' + b.locked_files.join(', '))).join('; ')}). Please close that browser and click Import again.
            </div>
          ` : ''}
          ${ffNeedsPw ? `
            <div class="row" style="gap:6px;margin-top:8px;">
              <input id="ob-ff-primary-pw" type="password" placeholder="Enter Firefox Primary Password to decrypt logins" style="flex:1;" />
              <button id="ob-ff-retry" class="btn-secondary btn-sm">Retry with Password</button>
            </div>
          ` : ''}
          ${v20Browsers.length > 0 ? `
            <div style="margin-top:10px;padding:10px;border-radius:10px;background:rgba(245,185,66,0.08);border:1px solid rgba(245,185,66,0.35);">
              <div style="font-size:12.5px;font-weight:600;color:#f5b942;">App-Bound Encrypted Passwords Detected</div>
              <p class="muted" style="font-size:12px;margin:4px 0 8px;">Everything else imported directly. For app-bound (v20) passwords, export a CSV from that browser and drop it below:</p>
              <div class="row" style="gap:6px;flex-wrap:wrap;margin-bottom:8px;">
                ${v20Browsers.map(b => `
                  <button class="btn-secondary btn-sm ob-open-export" data-key="${escapeHtml(b.browser_key)}" data-url="${escapeHtml(b.export_passwords_url)}">
                    Open ${escapeHtml(b.browser_name)} Password Export
                  </button>
                `).join('')}
              </div>
              <div id="ob-csv-dropzone" style="border:1.5px dashed var(--accent);border-radius:10px;padding:12px;text-align:center;cursor:pointer;font-size:12px;color:var(--muted);">
                Drop exported passwords <code>.csv</code> here — or click to choose file
              </div>
            </div>
          ` : ''}
        </div>
      `;
    }

    ov.innerHTML = `
      <div class="onboard-card" style="max-width:620px;max-height:88vh;overflow-y:auto;">
        ${onboardingFromSettings ? `
          <div class="row-between" style="margin-bottom:8px;">
            <strong style="font-size:15px;">Import from Other Browsers</strong>
            <button id="ob-close-settings-imp" class="btn-ghost btn-sm">Close ✕</button>
          </div>
        ` : `
          <div class="onboard-steps">
            <div class="onboard-dots">${dots}</div>
            <span class="muted">Step 2 of 4</span>
          </div>
          <div class="onboard-hero">
            <div class="onboard-crest">📥</div>
            <div>
              <h2>One-Click Import</h2>
              <p>Import directly from up to 5 browsers at once — 100% local, zero network, temp copies wiped immediately.</p>
            </div>
          </div>
        `}

        <div class="card">
          <div class="row-between" style="margin-bottom:6px;">
            <strong>Select Browsers / Profiles (${onboardingSelectedIds.size}/${maxSel})</strong>
            <button id="ob-refresh-src" class="btn-ghost btn-sm" ${onboardingImporting ? 'disabled' : ''}>Refresh</button>
          </div>
          ${atLimit && onboardingSources.length > maxSel ? `<div class="muted" style="font-size:11.5px;color:#f5b942;margin-bottom:6px;">Maximum ${maxSel} profiles selected at once. Uncheck one to pick another.</div>` : ''}
          <div class="onboard-source-list" style="max-height:175px;overflow-y:auto;">${srcHtml}</div>
        </div>

        <div class="card">
          <strong style="display:block;margin-bottom:6px;">Data to Import</strong>
          <div style="display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:6px 12px;">
            ${optRow('bookmarks', 'Bookmarks', 'keep folders')}
            ${optRow('history', 'History', '')}
            ${optRow('passwords', 'Saved Passwords', 'encrypted vault')}
            ${optRow('tabs', 'Open & Pinned Tabs', 'last session')}
            ${optRow('autofill', 'Autofill & Addresses', '')}
            ${optRow('search_engines', 'Search Engines', '')}
            ${optRow('cookies', 'Cookies', 'optional')}
          </div>
          ${vaultNotice}
          <div class="row" style="gap:8px;margin-top:10px;flex-wrap:wrap;">
            <button id="ob-run-import" class="btn-primary" ${onboardingImporting || onboardingSelectedIds.size === 0 ? 'disabled' : ''}>
              ${onboardingImporting ? 'Importing...' : `Import (${onboardingSelectedIds.size})`}
            </button>
            <button id="ob-imp-bm-file" class="btn-secondary btn-sm" ${onboardingImporting ? 'disabled' : ''}>Bookmarks File (.html/.json)</button>
            <button id="ob-imp-csv" class="btn-secondary btn-sm" ${onboardingImporting ? 'disabled' : ''}>Passwords CSV</button>
          </div>
        </div>

        ${progressHtml}
        ${summaryHtml}
        ${onboardingImportMsg ? `<div class="muted" style="color:var(--ok);font-size:12px;">${escapeHtml(onboardingImportMsg)}</div>` : ''}

        ${onboardingFromSettings ? '' : `
          <div class="onboard-footer">
            <button id="ob-back-2" class="btn-ghost btn-sm">← Back</button>
            <div class="row" style="gap:8px;">
              <button id="ob-skip-2" class="btn-secondary btn-sm">Skip</button>
              <button id="ob-next-2" class="btn-primary">Next →</button>
            </div>
          </div>
        `}
      </div>
    `;

    const closeBtn = document.getElementById('ob-close-settings-imp');
    if (closeBtn) closeBtn.addEventListener('click', () => closeOnboardingWizard(false));

    const refBtn = document.getElementById('ob-refresh-src');
    if (refBtn) {
      refBtn.addEventListener('click', () => {
        onboardingSourcesLoaded = false;
        ensureOnboardingSourcesLoaded(true);
      });
    }

    ov.querySelectorAll('.ob-src-chk').forEach(chk => {
      chk.addEventListener('change', () => {
        const id = chk.dataset.id;
        if (chk.checked) {
          if (onboardingSelectedIds.size < maxSel) onboardingSelectedIds.add(id);
        } else {
          onboardingSelectedIds.delete(id);
        }
        renderOnboarding();
      });
    });

    ov.querySelectorAll('.ob-opt-chk').forEach(chk => {
      chk.addEventListener('change', () => {
        onboardingImportOpts[chk.dataset.key] = chk.checked;
        renderOnboarding();
      });
    });

    const unlockBtn = document.getElementById('ob-vault-unlock');
    if (unlockBtn) {
      unlockBtn.addEventListener('click', async () => {
        const pw = (document.getElementById('ob-vault-pw')?.value || '');
        if (!pw || (!vSt.initialized && pw.length < 8)) {
          showToast(tr('Enter a master password (at least 8 characters)'));
          return;
        }
        try {
          if (vSt.initialized) {
            await invoke('vault_unlock', { masterPassword: pw });
          } else {
            await invoke('vault_create', { masterPassword: pw });
          }
          await refreshSnapshot();
          showToast(tr('Local Password Vault unlocked'));
          renderOnboarding();
        } catch (err) {
          showToast(String(err));
        }
      });
    }

    const executeMultiImport = async (ffPrimaryPw = null) => {
      const ids = Array.from(onboardingSelectedIds).slice(0, maxSel);
      if (ids.length === 0) return;
      // If user typed a vault master password inline without clicking Unlock first, unlock automatically
      const inlinePw = document.getElementById('ob-vault-pw')?.value || '';
      if (onboardingImportOpts.passwords && !vSt.unlocked && inlinePw.length >= 8) {
        try {
          if (vSt.initialized) {
            await invoke('vault_unlock', { masterPassword: inlinePw });
          } else {
            await invoke('vault_create', { masterPassword: inlinePw });
          }
          await refreshSnapshot();
        } catch (err) {
          showToast('Vault unlock failed: ' + err);
        }
      }
      onboardingImporting = true;
      onboardingImportSummary = null;
      onboardingImportMsg = '';
      onboardingImportProgress = { current_index: 1, total_browsers: ids.length, browser_name: 'Starting', step: 'Preparing', percent: 5 };
      renderOnboarding();
      try {
        const summary = await invoke('run_multi_browser_import', {
          request: {
            profile_ids: ids,
            options: onboardingImportOpts,
            firefox_primary_password: ffPrimaryPw,
          },
        });
        onboardingImportSummary = summary;
        await refreshSnapshot();
      } catch (err) {
        onboardingImportMsg = 'Import error: ' + String(err);
      } finally {
        onboardingImporting = false;
        onboardingImportProgress = null;
        renderOnboarding();
      }
    };

    const runBtn = document.getElementById('ob-run-import');
    if (runBtn) runBtn.addEventListener('click', () => executeMultiImport(null));

    const ffRetryBtn = document.getElementById('ob-ff-retry');
    if (ffRetryBtn) {
      ffRetryBtn.addEventListener('click', () => {
        const fpw = document.getElementById('ob-ff-primary-pw')?.value || '';
        executeMultiImport(fpw);
      });
    }

    ov.querySelectorAll('.ob-open-export').forEach(btn => {
      btn.addEventListener('click', async () => {
        try {
          const msg = await invoke('open_browser_password_export', {
            browserKey: btn.dataset.key,
            exportUrl: btn.dataset.url,
          });
          showToast(msg);
        } catch (err) {
          showToast(String(err));
        }
      });
    });

    const handleCsvText = async (csvText) => {
      try {
        const res = await invoke('import_passwords_csv_text', { csvText });
        onboardingImportMsg = `Imported ${res.imported} password(s) from CSV into your encrypted vault (${res.skipped_duplicates} duplicate(s) skipped).`;
        await refreshSnapshot();
        renderOnboarding();
      } catch (err) {
        showToast('CSV import failed: ' + err);
      }
    };

    const runCsvPicker = async () => {
      const picked = await dialog.open({
        multiple: false,
        filters: [{ name: 'Password CSV', extensions: ['csv'] }],
      });
      if (!picked) return;
      try {
        const res = await invoke('import_passwords_csv', { path: picked });
        onboardingImportMsg = `Imported ${res.imported} password(s) into encrypted vault (${res.skipped_duplicates} duplicate(s) skipped).`;
        await refreshSnapshot();
        renderOnboarding();
      } catch (err) {
        showToast('CSV import failed: ' + err);
      }
    };

    const dropzone = document.getElementById('ob-csv-dropzone');
    if (dropzone) {
      dropzone.addEventListener('click', runCsvPicker);
      dropzone.addEventListener('dragover', (e) => {
        e.preventDefault();
        dropzone.style.background = 'rgba(124,140,255,0.12)';
      });
      dropzone.addEventListener('dragleave', () => {
        dropzone.style.background = '';
      });
      dropzone.addEventListener('drop', (e) => {
        e.preventDefault();
        dropzone.style.background = '';
        const file = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
        if (!file) return;
        const reader = new FileReader();
        reader.onload = () => handleCsvText(String(reader.result || ''));
        reader.readAsText(file);
      });
    }

    document.getElementById('ob-imp-bm-file').addEventListener('click', async () => {
      const picked = await dialog.open({
        multiple: false,
        filters: [{ name: 'Bookmarks', extensions: ['html', 'htm', 'json', 'jsonlz4'] }],
      });
      if (!picked) return;
      try {
        const res = await invoke('import_bookmarks_file', { path: picked });
        onboardingImportMsg = res.speed_dial_added > 0 ? `Imported ${res.imported} bookmark(s) (${res.speed_dial_added} added to Speed Dial, ${res.skipped_duplicates} duplicate(s) skipped).` : `Imported ${res.imported} bookmark(s) from file (${res.skipped_duplicates} duplicate(s) skipped).`;
        await refreshSnapshot();
        renderOnboarding();
      } catch (err) {
        showToast('Import failed: ' + err);
      }
    });

    const csvBtn = document.getElementById('ob-imp-csv');
    if (csvBtn) csvBtn.addEventListener('click', runCsvPicker);

    const back2 = document.getElementById('ob-back-2');
    if (back2) back2.addEventListener('click', () => { onboardingStep = 1; renderOnboarding(); });
    const skip2 = document.getElementById('ob-skip-2');
    if (skip2) skip2.addEventListener('click', () => { onboardingStep = onboardingFromSettings ? 4 : 3; renderOnboarding(); });
    const next2 = document.getElementById('ob-next-2');
    if (next2) next2.addEventListener('click', () => { onboardingStep = onboardingFromSettings ? 4 : 3; renderOnboarding(); });
    return;
  }

  if (onboardingStep === 3) {
    renderUseCaseStep(ov, dots, 4);
    return;
  }

  // Step 3: Pick Your Accent & Default Browser
  const accents = ['#7c8cff', '#fa1e4e', '#00e5c0', '#f5b942', '#2de38c', '#38bdf8', '#f472b6', '#a855f7'];
  const isDefault = Boolean(snapshot && snapshot.is_default_browser);
  ov.innerHTML = `
    <div class="onboard-card">
      <div class="onboard-steps">
        <div class="onboard-dots">${dots}</div>
        <span class="muted">Step 4 of 4</span>
      </div>
      <div class="onboard-hero">
        <div class="onboard-crest">🎨</div>
        <div>
          <h2>Pick Your Accent &amp; Finish Setup</h2>
          <p>Dark mode is always on. Pick a preset or accent color and optionally set MoonBrowser as your default browser.</p>
        </div>
      </div>
      <div class="card">
        <strong>Dark Theme Preset</strong>
        <div class="theme-swatch-row">
          <button class="theme-chip ${onboardingPreset === 'moon_purple' ? 'active' : ''}" data-preset="moon_purple" data-accent="#7c8cff">
            <span class="swatch-dot" style="background:#7c8cff;"></span>Moon Purple
          </button>
          <button class="theme-chip ${onboardingPreset === 'eclipse_red' ? 'active' : ''}" data-preset="eclipse_red" data-accent="#fa1e4e">
            <span class="swatch-dot" style="background:#fa1e4e;"></span>Eclipse Red
          </button>
          <button class="theme-chip ${onboardingPreset === 'nebula_teal' ? 'active' : ''}" data-preset="nebula_teal" data-accent="#00e5c0">
            <span class="swatch-dot" style="background:#00e5c0;"></span>Nebula Teal
          </button>
        </div>
        <strong style="margin-top:4px;">Accent Color</strong>
        <div class="onboard-accent-row">
          ${accents.map(hex => `<button class="accent-dot-btn ${onboardingAccent.toLowerCase() === hex ? 'active' : ''}" data-hex="${hex}" style="background:${hex};" title="${hex}"></button>`).join('')}
          <input id="ob-custom-accent" type="color" value="${escapeHtml(onboardingAccent)}" style="width:36px;height:28px;padding:1px;border-radius:6px;" title="Custom accent" />
        </div>
      </div>
      <div class="card">
        <div class="row-between">
          <div>
            <strong>Default Browser</strong>
            <div class="muted" style="font-size:12px;">${isDefault ? 'MoonBrowser is already your default browser ✓' : 'Open links from other apps in MoonBrowser automatically.'}</div>
          </div>
          <button id="ob-set-default" class="${isDefault ? 'btn-secondary' : 'btn-primary'} btn-sm" ${isDefault ? 'disabled' : ''}>
            ${isDefault ? 'Default ✓' : 'Set as Default'}
          </button>
        </div>
      </div>
      <div class="onboard-footer">
        <button id="ob-back-3" class="btn-ghost btn-sm">← Back</button>
        <button id="ob-finish" class="btn-primary">Start Browsing ☾</button>
      </div>
    </div>
  `;

  ov.querySelectorAll('.theme-chip').forEach(btn => {
    btn.addEventListener('click', () => {
      onboardingPreset = btn.dataset.preset;
      onboardingAccent = btn.dataset.accent;
      applyThemeFromSettings({ ...(snapshot ? snapshot.settings : {}), theme_preset: onboardingPreset, accent_color: onboardingAccent });
      renderOnboarding();
    });
  });

  ov.querySelectorAll('.accent-dot-btn').forEach(btn => {
    btn.addEventListener('click', () => {
      onboardingAccent = btn.dataset.hex;
      applyThemeFromSettings({ ...(snapshot ? snapshot.settings : {}), theme_preset: onboardingPreset, accent_color: onboardingAccent });
      renderOnboarding();
    });
  });

  document.getElementById('ob-custom-accent').addEventListener('input', (e) => {
    onboardingAccent = e.target.value;
    applyThemeFromSettings({ ...(snapshot ? snapshot.settings : {}), theme_preset: onboardingPreset, accent_color: onboardingAccent });
  });

  const defBtn = document.getElementById('ob-set-default');
  if (defBtn && !isDefault) {
    defBtn.addEventListener('click', async () => {
      try {
        await invoke('open_default_browser_settings');
        showToast(tr('Select MoonBrowser in Windows Default Apps'));
      } catch (err) {
        showToast(String(err));
      }
    });
  }

  document.getElementById('ob-back-3').addEventListener('click', () => {
    onboardingStep = onboardingFromSettings ? 2 : 3;
    renderOnboarding();
    ensureOnboardingSourcesLoaded();
  });
  document.getElementById('ob-finish').addEventListener('click', () => closeOnboardingWizard(true));
}

function updateGhostBannerUi(st) {
  ghostTorStatus = st;
  const isGhost = Boolean(snapshot && snapshot.is_ghost_window);
  document.body.classList.toggle('ghost-mode', isGhost);
  const incogBtn = document.getElementById('btn-new-incognito');
  if (incogBtn) incogBtn.classList.toggle('hidden', isGhost);
  const newTabBtn = document.getElementById('btn-new-tab');
  if (newTabBtn) newTabBtn.title = isGhost ? 'New Ghost Tab (Tor) (Ctrl+T)' : 'New Tab (Ctrl+T)';

  const badge = document.getElementById('ghost-badge');
  const banner = document.getElementById('ghost-tor-banner');
  const txt = document.getElementById('ghost-tor-text');
  const ovTitle = document.getElementById('ghost-ov-title');
  const ovMsg = document.getElementById('ghost-ov-msg');
  const ovBar = document.getElementById('ghost-ov-bar');

  if (badge) {
    badge.classList.toggle('hidden', !isGhost);
    if (isGhost) {
      if (st && st.error) badge.textContent = '👻 GHOST · Tor Offline (Blocked)';
      else badge.textContent = (st && st.ready) ? '👻 GHOST · Tor Ready' : `👻 GHOST · Tor ${st ? st.progress : 0}%`;
    }
  }
  if (ovTitle && ovMsg && ovBar && isGhost) {
    if (st && st.error) {
      ovTitle.textContent = tr('Tor Disconnected — Traffic Blocked');
      ovMsg.textContent = st.error;
      ovBar.style.width = '0%';
    } else {
      const pct = st ? (st.progress || 5) : 5;
      ovTitle.textContent = `Connecting to Tor (${pct}%)...`;
      ovMsg.textContent = tr('Ghost Window fails closed: no pages or DNS queries leave your device until Tor finishes bootstrapping.');
      ovBar.style.width = `${pct}%`;
    }
  }
  const retryBtn = document.getElementById('btn-ghost-retry');
  if (retryBtn) retryBtn.classList.toggle('hidden', !(isGhost && st && st.error));
  if (banner && txt) {
    if (isGhost && (!st || !st.ready)) {
      txt.textContent = (st && st.error)
        ? `👻 ${st.error}`
        : `👻 ${(st && st.message) || 'Connecting to Tor...'} — Fail-closed (no direct traffic allowed)`;
      banner.classList.remove('hidden');
    } else {
      banner.classList.add('hidden');
    }
    syncLayoutInsets();
  }
}

let lastReaperKey = '';
function renderReaperTabs() {
  const box = document.getElementById('ctrl-reaper-tabs');
  if (!box || !snapshot) return;
  const liveTabs = snapshot.tabs
    .filter(t => t.url && t.url !== 'moon://newtab' && (!t.sleeping || t.id === snapshot.active_tab_id))
    .sort((a, b) => (b.blocked_count || 0) - (a.blocked_count || 0));
  const reaperKey = liveTabs.map(t => [t.id, t.title || '', t.url || '', t.playing_audio ? 1 : 0, t.id === snapshot.active_tab_id ? 1 : 0].join('\t')).join('\n')
    + '|' + (typeof uiLang === 'function' ? uiLang() : 'en');
  if (reaperKey === lastReaperKey && box.childElementCount > 0) return;
  lastReaperKey = reaperKey;
  if (liveTabs.length === 0) {
    box.innerHTML = `<p class="muted">${escapeHtml(tr('No active web tabs running.'))}</p>`;
    return;
  }
  box.innerHTML = '';
  for (const t of liveTabs) {
    const isAct = t.id === snapshot.active_tab_id;
    const row = document.createElement('div');
    row.className = 'list-item';
    row.innerHTML = `
      <div class="row-between">
        <div style="min-width:0;flex:1;">
          <div class="list-item-title">${isAct ? '● ' : ''}${escapeHtml(t.title || t.url)}</div>
          <div class="list-item-sub">${t.playing_audio ? '🔊 ' : ''}${escapeHtml(t.url)}</div>
        </div>
        <div class="row reaper-actions">
          ${!isAct ? `<button class="btn-secondary btn-sm ht-sleep">${escapeHtml(tr('Sleep'))}</button>` : ''}
          <button class="btn-danger btn-sm ht-kill">${escapeHtml(tr('Close'))}</button>
        </div>
      </div>
    `;
    const sl = row.querySelector('.ht-sleep');
    if (sl) sl.addEventListener('click', async () => {
      await invoke('sleep_tab_by_id', { tabId: t.id });
      setTimeout(async () => { await refreshSnapshot(); renderReaperTabs(); }, 200);
    });
    row.querySelector('.ht-kill').addEventListener('click', async () => {
      const snap = await invoke('close_tab', { tabId: t.id });
      applySnapshot(snap);
      renderReaperTabs();
    });
    box.appendChild(row);
  }
}

let lastPanelDataKey = '';
function panelDataKey() {
  if (!snapshot) return '';
  if (openPanel === 'settings') return 'settings|' + JSON.stringify(snapshot.settings) + '|' + snapshot.is_default_browser + '|' + JSON.stringify(snapshot.adblock_meta);
  if (openPanel === 'bookmarks') return 'bookmarks|' + JSON.stringify(snapshot.bookmarks) + '|' + ((activeTab() || {}).url || '');
  return '';
}
function applySnapshot(next) {
  // Responses can arrive out of order. The host numbers every snapshot, so an older one
  // never replaces newer tab state (a tab that was just opened would vanish from the strip).
  if (!next || (snapshot && next.seq < snapshot.seq)) return;
  snapshot = next;
  renderChrome();
  if (typeof moonRefreshVisitedBookmarkFavicons === 'function' && snapshot) moonRefreshVisitedBookmarkFavicons(snapshot.tabs);
  if (snapshot && snapshot.is_ghost_window) {
    updateGhostBannerUi(ghostTorStatus || snapshot.ghost_tor_status);
  }
  if (openPanel === 'bookmarks' || openPanel === 'settings') {
    const key = panelDataKey();
    if (key !== lastPanelDataKey) {
      lastPanelDataKey = key;
      renderPanel();
    }
  } else if (openPanel === 'shields' || openPanel === 'qr') {
    renderPanel();
  } else if (openPanel === 'control') {
    renderReaperTabs();
  }
}

async function refreshSnapshot() {
  applySnapshot(await invoke('get_snapshot'));
}

// Coalesce bursts of 'tabs-changed' events (a single page load fires many) into one
// get_snapshot IPC + one chrome re-render per frame; never runs two fetches at once.
let snapshotRefreshQueued = false;
let snapshotRefreshRunning = false;
let snapshotRefreshAgain = false;
function scheduleSnapshotRefresh() {
  if (snapshotRefreshRunning) { snapshotRefreshAgain = true; return; }
  if (snapshotRefreshQueued) return;
  snapshotRefreshQueued = true;
  const run = async () => {
    snapshotRefreshQueued = false;
    snapshotRefreshRunning = true;
    try { await refreshSnapshot(); } catch (_) {}
    snapshotRefreshRunning = false;
    if (snapshotRefreshAgain) { snapshotRefreshAgain = false; scheduleSnapshotRefresh(); }
  };
  // rAF is paused while the window is hidden/minimized; fall back to a short timeout then.
  setTimeout(run, 0);
}

// --- Panels ---

function stopControlPolling() {
  lastReaperKey = '';
  if (controlPollTimer) {
    clearInterval(controlPollTimer);
    controlPollTimer = null;
  }
  if (totpPollTimer) {
    clearInterval(totpPollTimer);
    totpPollTimer = null;
  }
}

function destroyClosedPanelResources() {
  stopControlPolling();
  invoke('local_sync_stop').catch(() => {});
  const body = document.getElementById('panel-body');
  if (body) body.innerHTML = '';
  vaultEntries = [];
  breachResults = {};
  totpCodes = {};
  if (!paletteOpen) cachedHistory = [];
}

function togglePanel(name) {
  if (name === 'settings') {
    openSettingsPage();
    return;
  }
  stopControlPolling();
  openPanel = openPanel === name ? null : name;
  const side = document.getElementById('side-panel');
  if (!openPanel) {
    side.classList.add('hidden');
    destroyClosedPanelResources();
  } else {
    side.classList.remove('hidden');
    lastPanelDataKey = panelDataKey();
    renderPanel();
  }
  renderChrome();
}

async function renderPanel() {
  const titleEl = document.getElementById('panel-title');
  const body = document.getElementById('panel-body');
  if (!openPanel) return;

  if (openPanel === 'shields') {
    renderShieldsPanel(titleEl, body);
  } else if (openPanel === 'control') {
    await renderMoonControlPanel(titleEl, body);
  } else if (openPanel === 'qr') {
    await renderQrPanel(titleEl, body);
  } else if (openPanel === 'bookmarks') {
    await renderBookmarkManager(titleEl, body);
  } else if (openPanel === 'extensions') {
    await renderExtensionsPanel(titleEl, body);
  } else if (openPanel === 'history') {
    titleEl.textContent = tr('History');
    const hist = await invoke('get_history');
    cachedHistory = hist;
    let closed = [];
    try { closed = await invoke('list_closed_tabs'); } catch (_) { closed = []; }
    body.innerHTML = `
      <div class="row-between">
        <input id="hist-search" type="text" placeholder="${escapeHtml(tr('Filter history...'))}" style="flex:1;" />
        <button id="btn-clear-hist" class="btn-danger btn-sm">${escapeHtml(tr('Clear'))}</button>
      </div>
      <div id="closed-tabs-wrap"></div>
      <div id="hist-list" style="display:flex;flex-direction:column;gap:8px;"></div>
    `;
    const closedWrap = document.getElementById('closed-tabs-wrap');
    if (closed.length) {
      const head = document.createElement('div');
      head.className = 'muted';
      head.style.cssText = 'font-size:12px;margin:8px 0 4px;';
      head.textContent = tr('Recently closed');
      closedWrap.appendChild(head);
      for (const ct of closed.slice(0, 12)) {
        const row = document.createElement('div');
        row.className = 'list-item';
        row.style.cursor = 'pointer';
        row.innerHTML = `<div class="list-item-title">${escapeHtml(ct.title || ct.url)}</div><div class="list-item-sub">${escapeHtml(ct.url)}</div>`;
        row.addEventListener('click', async () => {
          applySnapshot(await invoke('reopen_closed_tab_at', { index: ct.index }));
          if (openPanel === 'history') renderPanel();
        });
        closedWrap.appendChild(row);
      }
    }
    const renderHistList = (q) => {
      const container = document.getElementById('hist-list');
      const filtered = hist.filter(h => {
        const title = String(h && h.title || '').toLowerCase();
        const url = String(h && h.url || '').toLowerCase();
        return !q || title.includes(q) || url.includes(q);
      });
      if (filtered.length === 0) {
        container.innerHTML = `<p class="muted">${escapeHtml(tr(q ? 'No matching history.' : 'No history entries.'))}</p>`;
        return;
      }
      container.innerHTML = '';
      for (const h of filtered.slice(0, 100)) {
        const div = document.createElement('div');
        div.className = 'list-item';
        div.style.cursor = 'pointer';
        div.dataset.url = h.url || '';
        div.innerHTML = `
          <div class="list-item-title">${escapeHtml(h.title || h.url || '')}</div>
          <div class="list-item-sub">${escapeHtml(h.url || '')}</div>
        `;
        const openHist = (e) => {
          moonOpenLibraryUrl(h.url, moonOpenMode(e, moonMiddleOpensBackground()));
        };
        div.addEventListener('click', openHist);
        div.addEventListener('auxclick', (e) => {
          if (e.button !== 1) return;
          e.preventDefault();
          openHist(e);
        });
        div.addEventListener('mousedown', (e) => { if (e.button === 1) e.preventDefault(); });
        container.appendChild(div);
      }
      moonBindLibraryKeys(container, '.list-item');
    };
    renderHistList('');
    const histSearch = document.getElementById('hist-search');
    histSearch.addEventListener('input', (e) => {
      renderHistList(e.target.value.trim().toLowerCase());
    });
    histSearch.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowDown') return;
      const first = document.querySelector('#hist-list .list-item');
      if (!first) return;
      e.preventDefault();
      first.focus();
      first.classList.add('selected');
    });
    document.getElementById('btn-clear-hist').addEventListener('click', async () => {
      const btn = document.getElementById('btn-clear-hist');
      if (!btn.dataset.armed) {
        btn.dataset.armed = '1';
        btn.textContent = tr('Clear history?');
        return;
      }
      await invoke('clear_history');
      showToast(tr('History cleared'));
      renderPanel();
    });
  } else if (openPanel === 'downloads') {
    titleEl.textContent = 'Downloads';
    await renderDownloadsPanel(body);
  } else if (openPanel === 'vault') {
    await renderVaultPanel(titleEl, body);
  } else if (openPanel === 'sync') {
    await renderLocalSyncPanel(titleEl, body);
  } else if (openPanel === 'settings') {
    renderSettingsPanel(titleEl, body);
  }
}

// --- Quick-access Downloads Panel (event-driven, no polling) ---

const DL_STATUS = {
  in_progress: 'Downloading', paused: 'Paused', completed: 'Completed',
  interrupted: 'Failed', cancelled: 'Cancelled', missing: 'File missing or moved',
};

function fmtBytes(n) {
  if (!(n > 0)) return '0 B';
  const u = ['B', 'KB', 'MB', 'GB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i ? 1 : 0)} ${u[i]}`;
}

function dlTypeLabel(name) {
  const m = /\.([a-z0-9]{1,5})$/i.exec(name || '');
  return m ? m[1].toUpperCase() : 'FILE';
}

async function renderDownloadsPanel(body) {
  const dls = await invoke('get_downloads');
  body.textContent = '';
  if (dls.length === 0) {
    const p = document.createElement('p');
    p.className = 'muted';
    p.textContent = 'No downloads yet.';
    body.appendChild(p);
    return;
  }
  const total = dls.reduce((a, d) => a + Math.max(0, d.total_bytes || d.bytes_received || 0), 0);
  const head = document.createElement('div');
  head.className = 'row-between dl-head';
  const sum = document.createElement('span');
  sum.className = 'muted';
  sum.textContent = `${dls.length} item${dls.length === 1 ? '' : 's'} · ${fmtBytes(total)}`;
  const clr = document.createElement('button');
  clr.className = 'btn-secondary btn-sm';
  clr.textContent = 'Clear completed';
  clr.addEventListener('click', () => invoke('clear_completed_downloads'));
  head.append(sum, clr);
  body.appendChild(head);

  for (const d of dls) {
    const active = d.state === 'in_progress' || d.state === 'paused';
    const done = d.state === 'completed';
    const pct = d.total_bytes > 0 ? Math.min(100, Math.round((d.bytes_received / d.total_bytes) * 100)) : 0;
    const row = document.createElement('div');
    row.className = 'dl-item' + (done ? ' dl-openable' : '') + ` dl-${d.state}`;
    row.title = done ? 'Open file' : '';

    const icon = document.createElement('div');
    icon.className = 'dl-icon';
    icon.textContent = dlTypeLabel(d.filename);
    const main = document.createElement('div');
    main.className = 'dl-main';
    const name = document.createElement('div');
    name.className = 'dl-name';
    name.textContent = d.filename; // untrusted: textContent only
    const sub = document.createElement('div');
    sub.className = 'dl-sub';
    sub.textContent = active
      ? `${DL_STATUS[d.state]} · ${pct}% · ${fmtBytes(d.bytes_received)}${d.total_bytes > 0 ? ' of ' + fmtBytes(d.total_bytes) : ''}`
      : `${DL_STATUS[d.state] || d.state} · ${fmtBytes(d.total_bytes || d.bytes_received)}`;
    main.append(name, sub);
    if (active) {
      const bar = document.createElement('div');
      bar.className = 'dl-bar';
      const fill = document.createElement('div');
      fill.style.width = pct + '%';
      bar.appendChild(fill);
      main.appendChild(bar);
    }

    const acts = document.createElement('div');
    acts.className = 'dl-actions';
    const btn = (label, title, fn, cls = 'icon-btn') => {
      const b = document.createElement('button');
      b.className = cls;
      b.textContent = label;
      b.title = title;
      b.setAttribute('aria-label', title);
      b.addEventListener('click', (e) => { e.stopPropagation(); fn(); });
      acts.appendChild(b);
    };
    const err = (e) => showToast(String(e));
    if (done) {
      btn('Open', 'Open file', () => invoke('open_download_file', { id: d.id }).catch(err), 'btn-secondary btn-sm');
      btn('📁', 'Show in folder', () => invoke('show_download_in_folder', { id: d.id }).catch(err));
    }
    if (d.state === 'in_progress') btn('⏸', 'Pause', () => invoke('pause_download', { id: d.id }));
    if (d.state === 'paused' || (d.can_resume && d.state !== 'completed' && d.state !== 'cancelled')) btn('▶', 'Resume', () => invoke('resume_download', { id: d.id }));
    if (d.state === 'interrupted' || d.state === 'cancelled') {
      btn(tr('Retry download'), 'Retry download', () => invoke('retry_download', { id: d.id }).then(applySnapshot).catch(err), 'btn-secondary btn-sm');
    }
    if (active) btn('✕', 'Cancel download', () => invoke('cancel_download', { id: d.id }));
    btn('🔗', 'Copy download URL', () => {
      if (navigator.clipboard) navigator.clipboard.writeText(d.url || '').then(() => showToast(tr('Download URL copied'))).catch(err);
    });
    if (!active) btn('🗑', 'Remove from list', () => invoke('remove_download', { id: d.id }));

    if (done) row.addEventListener('click', () => invoke('open_download_file', { id: d.id }).catch(err));
    row.append(icon, main, acts);
    body.appendChild(row);
  }
}

// --- Privacy Shield Panel (per-page breakdown & per-site controls) ---

function renderShieldsPanel(titleEl, body) {
  titleEl.textContent = 'Moon Shield';
  const tab = activeTab();
  const s = snapshot.settings;
  let host = 'Current Page';
  try {
    if (tab && tab.url && tab.url.startsWith('http')) host = new URL(tab.url).hostname;
  } catch (_) {}
  const on = snapshot.active_site_adblock_enabled;

  body.innerHTML = `
    <div class="card">
      <div class="row-between">
        <div>
          <strong style="font-size:14px;">${escapeHtml(host)}</strong>
          <div class="${on ? 'ok-text' : 'muted'}">${on ? 'Shields are UP for this site' : 'Shields are DOWN for this site'}</div>
        </div>
        <button id="btn-shield-toggle-site" class="${on ? 'btn-primary' : 'btn-secondary'} btn-sm">
          ${on ? 'UP' : 'DOWN'}
        </button>
      </div>
    </div>

    <div class="stat-grid">
      <div class="stat-box">
        <span class="stat-val">${tab ? (tab.ads_blocked || 0) : 0}</span>
        <span class="stat-label">Ads Blocked</span>
      </div>
      <div class="stat-box">
        <span class="stat-val">${tab ? (tab.trackers_blocked || 0) : 0}</span>
        <span class="stat-label">Trackers &amp; Malware</span>
      </div>
      <div class="stat-box">
        <span class="stat-val">${tab ? (tab.fingerprinters_blocked || 0) : 0}</span>
        <span class="stat-label">Fingerprinting</span>
      </div>
      <div class="stat-box">
        <span class="stat-val">${tab ? (tab.cookie_banners_blocked || 0) : 0}</span>
        <span class="stat-label">Cookie Banners</span>
      </div>
    </div>

    <div class="card">
      <strong>Per-Site Controls</strong>
      <label class="switch-row">
        <span>Allow WebRTC (calls / meetings)${snapshot.is_ghost_window ? ' — Locked OFF in Ghost' : ''}</span>
        <input id="chk-site-webrtc" type="checkbox" ${snapshot.active_site_webrtc_allowed ? 'checked' : ''} ${snapshot.is_ghost_window ? 'disabled' : ''} />
      </label>
      <label class="switch-row">
        <span>Force Dark Mode for this site</span>
        <input id="chk-site-dark" type="checkbox" ${snapshot.active_site_force_dark ? 'checked' : ''} />
      </label>
      <div class="row-between">
        <span class="muted">Page Zoom (${Math.round((snapshot.active_site_zoom || 1) * 100)}%)</span>
        <div class="row">
          <button id="btn-sh-zout" class="btn-secondary btn-sm">-</button>
          <button id="btn-sh-zrst" class="btn-secondary btn-sm">100%</button>
          <button id="btn-sh-zin" class="btn-secondary btn-sm">+</button>
        </div>
      </div>
      <div class="row-between" style="margin-top:6px;">
        <button id="btn-sh-zap" class="btn-secondary btn-sm">${escapeHtml(tr('Block this element'))}</button>
        ${(snapshot.active_site_cosmetic_count || 0) > 0 ? `<button id="btn-sh-clear-zap" class="btn-secondary btn-sm">${escapeHtml(tr('Clear blocked elements'))} (${snapshot.active_site_cosmetic_count})</button>` : ''}
      </div>
    </div>

    <div class="card">
      <strong>Active Protections</strong>
      <div class="muted">• Lists: EasyList, EasyPrivacy, uBlock Privacy, Peter Lowe, AdGuard Tracking, URLhaus Malware, EasyList Cookie</div>
      <div class="muted">• Fingerprinting farbling (session+site): ${s.fingerprinting_protection ? 'ON (Canvas, WebGL, Audio, Fonts, Hardware)' : 'OFF'}</div>
      <div class="muted">• WebRTC IP leak guard (Local + Public IP): ${(snapshot.active_site_webrtc_allowed && !snapshot.is_ghost_window) ? 'ALLOWED for this site' : 'BLOCKED'}</div>
      <div class="muted">• Third-party cookies &amp; unpartitioned storage: ${s.block_third_party_cookies ? 'BLOCKED &amp; PARTITIONED' : 'OFF'}</div>
      <div class="muted">• Global Privacy Control (Sec-GPC: 1): ON</div>
      <div class="muted">• Tracking URL params stripped &amp; redirects unwrapped: ${s.strip_tracking_params ? 'ON' : 'OFF'}</div>
      <div class="muted">• Auto-redirect AMP to canonical: ${s.redirect_amp ? 'ON' : 'OFF'}</div>
      <div class="muted">• Block autoplay with sound: ${s.block_autoplay_sound ? 'ON' : 'OFF'}</div>
      <div class="muted">• Safety: ${s.safeguard_enabled !== false ? 'Moon SafeGuard + ' : ''}${featIsWindows() && s.smartscreen_enabled && !snapshot.is_ghost_window ? 'Microsoft SmartScreen + ' : ''}Site Isolation + Dangerous Download Guard</div>
      <button id="btn-shield-open-settings" class="btn-secondary btn-sm" style="margin-top:4px;">Privacy Settings</button>
    </div>
  `;

  document.getElementById('btn-shield-toggle-site').addEventListener('click', async () => {
    const next = await invoke('toggle_site_adblock');
    applySnapshot(next);
    showToast(next.active_site_adblock_enabled ? tr('Shields UP for site') : tr('Shields DOWN for site'));
  });
  document.getElementById('chk-site-webrtc').addEventListener('change', async () => {
    const next = await invoke('toggle_site_webrtc');
    applySnapshot(next);
    showToast(next.active_site_webrtc_allowed ? tr('WebRTC allowed for this site') : tr('WebRTC blocked for this site'));
  });
  document.getElementById('chk-site-dark').addEventListener('change', async () => {
    const next = await invoke('toggle_site_force_dark');
    applySnapshot(next);
  });
  document.getElementById('btn-sh-zout').addEventListener('click', () => changeZoom(-0.1));
  document.getElementById('btn-sh-zin').addEventListener('click', () => changeZoom(0.1));
  document.getElementById('btn-sh-zrst').addEventListener('click', () => invoke('set_site_zoom', { zoom: 1.0 }).then(applySnapshot));
  const zapBtn = document.getElementById('btn-sh-zap');
  if (zapBtn) zapBtn.addEventListener('click', () => {
    togglePanel('shields');
    invoke('start_element_picker').catch(() => {});
  });
  const clearZapBtn = document.getElementById('btn-sh-clear-zap');
  if (clearZapBtn) clearZapBtn.addEventListener('click', async () => {
    const next = await invoke('clear_site_cosmetic_rules');
    applySnapshot(next);
    showToast(tr('Cleared blocked elements for this site'));
  });
  document.getElementById('btn-shield-open-settings').addEventListener('click', () => togglePanel('settings'));
}

// --- Moon Control Panel (Live RAM / CPU, Background-Only RAM Cap, Tab Reaper) ---

async function renderMoonControlPanel(titleEl, body) {
  titleEl.textContent = tr('Moon Control');
  lastReaperKey = '';
  try {
    snapshot = await invoke('get_snapshot');
  } catch (_) {}
  const s = snapshot.settings;
  body.innerHTML = `
    <div class="stat-grid">
      <div class="stat-box">
        <span class="stat-val" id="ctrl-priv-ram">...</span>
        <span class="stat-label">${escapeHtml(tr('Private RAM (MB)'))}</span>
      </div>
      <div class="stat-box">
        <span class="stat-val" id="ctrl-cpu">...</span>
        <span class="stat-label">${escapeHtml(tr('MoonBrowser CPU'))}</span>
      </div>
      <div class="stat-box">
        <span class="stat-val" id="ctrl-ws-ram">...</span>
        <span class="stat-label">${escapeHtml(tr('Working Set (MB)'))}</span>
      </div>
      <div class="stat-box">
        <span class="stat-val" id="ctrl-procs">...</span>
        <span class="stat-label">${escapeHtml(tr('Processes'))}</span>
      </div>
    </div>

    <div class="card">
      <strong>${escapeHtml(tr('Soft RAM Cap (Background Tabs Only)'))}</strong>
      <p class="muted">${escapeHtml(tr('When Private RAM exceeds this cap, MoonBrowser sleeps your oldest inactive background tab. Never freezes the active tab or throttles games.'))}</p>
      <select id="ctrl-ram-cap">
        <option value="0" ${s.ram_limit_mb === 0 ? 'selected' : ''}>${escapeHtml(tr('Off (Manual / Timer Only)'))}</option>
        <option value="600" ${s.ram_limit_mb === 600 ? 'selected' : ''}>${escapeHtml(tr('600 MB (Ultra Light)'))}</option>
        <option value="800" ${s.ram_limit_mb === 800 ? 'selected' : ''}>${escapeHtml(tr('800 MB'))}</option>
        <option value="1024" ${s.ram_limit_mb === 1024 ? 'selected' : ''}>${escapeHtml(tr('1024 MB (1 GB)'))}</option>
        <option value="1536" ${s.ram_limit_mb === 1536 ? 'selected' : ''}>${escapeHtml(tr('1536 MB (1.5 GB)'))}</option>
        <option value="2048" ${s.ram_limit_mb === 2048 ? 'selected' : ''}>${escapeHtml(tr('2048 MB (2 GB)'))}</option>
      </select>
      <button id="btn-ctrl-sleep-all" class="btn-primary btn-sm">${escapeHtml(tr('Sleep All Inactive Tabs Now'))}</button>
    </div>

    <div class="card">
      <strong>${escapeHtml(tr('Tab Reaper (Live Tabs)'))}</strong>
      <div id="ctrl-reaper-tabs" style="display:flex;flex-direction:column;gap:6px;"></div>
    </div>
  `;

  document.getElementById('ctrl-ram-cap').addEventListener('change', async (e) => {
    const cap = parseInt(e.target.value, 10) || 0;
    const next = { ...snapshot.settings, ram_limit_mb: cap };
    const snap = await invoke('update_settings', { settings: next });
    applySnapshot(snap);
    showToast(cap > 0 ? tr('Background RAM cap set to {n} MB').replace('{n}', String(cap)) : tr('RAM cap turned off'));
  });

  document.getElementById('btn-ctrl-sleep-all').addEventListener('click', async () => {
    const count = await invoke('sleep_inactive_tabs_now');
    showToast(count > 0 ? tr('Slept {n} inactive tab(s)').replace('{n}', String(count)) : tr('No inactive tabs to sleep'));
    await refreshSnapshot();
    renderReaperTabs();
  });

  async function refreshStats() {
    if (openPanel !== 'control') {
      stopControlPolling();
      return;
    }
    try {
      const st = await invoke('get_control_stats');
      const pEl = document.getElementById('ctrl-priv-ram');
      if (!pEl) return;
      pEl.textContent = `${st.private_ram_mb.toFixed(1)}`;
      document.getElementById('ctrl-ws-ram').textContent = `${st.working_set_mb.toFixed(1)}`;
      document.getElementById('ctrl-cpu').textContent = `${st.cpu_percent.toFixed(1)}%`;
      document.getElementById('ctrl-procs').textContent = `${st.process_count}`;
      renderReaperTabs();
    } catch (_) {}
  }

  renderReaperTabs();
  await refreshStats();
  if (openPanel !== 'control') return;
  stopControlPolling();
  controlPollTimer = setInterval(refreshStats, 2000);
}

// --- QR Code Panel (100% Local SVG) ---

// Lazy-load qr.js only when user opens QR panel (zero startup parse overhead)
let qrScriptPromise = null;
function ensureQrLoaded() {
  if (window.MoonQR) return Promise.resolve();
  if (!qrScriptPromise) {
    qrScriptPromise = new Promise((resolve) => {
      const s = document.createElement('script');
      s.src = 'qr.js';
      s.onload = () => resolve();
      s.onerror = () => resolve();
      document.head.appendChild(s);
    });
  }
  return qrScriptPromise;
}

async function renderLocalSyncPanel(titleEl, body) {
  titleEl.textContent = tr('Local Wi-Fi Sync');
  await ensureQrLoaded();
  if (snapshot && snapshot.is_ghost_window) {
    body.innerHTML = `
      <div class="card">
        <strong>${escapeHtml(tr('Disabled in Ghost Window'))}</strong>
        <p class="muted">${escapeHtml(tr('Local Wi-Fi Sync is blocked inside Tor Ghost Windows so zero local network traffic occurs.'))}</p>
      </div>
    `;
    return;
  }
  const st = await invoke('vault_status');
  const session = await invoke('local_sync_status');
  let peerSnap = await invoke('local_sync_peers_list').catch(() => ({ lan_discovery_enabled: false, discovery_active: false, peers: [] }));
  if (peerSnap.lan_discovery_enabled && !peerSnap.discovery_active) {
    peerSnap = await invoke('local_sync_discovery_start').catch(() => peerSnap);
  }

  const pairedCardsHtml = (peerSnap.peers || []).length
    ? peerSnap.peers.map((p) => {
        const online = !!p.discovered_ip;
        const statusText = online
          ? `${tr('Nearby on LAN')} (${escapeHtml(p.discovered_ip)})`
          : tr('Remembered · Waiting for peer on Wi-Fi');
        return `
          <div class="row" style="justify-content:space-between;align-items:center;padding:6px 0;border-top:1px solid var(--border);gap:6px;">
            <div style="min-width:0;flex:1;">
              <div style="font-weight:600;font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(p.device_name)}</div>
              <div class="muted" style="font-size:11px;">${statusText}</div>
            </div>
            <button class="btn-primary btn-sm btn-sync-resync" data-peer="${escapeHtml(p.device_id)}" title="${escapeHtml(tr('One-Tap Re-Sync'))}">${escapeHtml(online ? tr('One-Tap Re-Sync') : tr('Re-Sync'))}</button>
            <button class="btn-ghost btn-sm btn-sync-forget" data-peer="${escapeHtml(p.device_id)}">${escapeHtml(tr('Forget'))}</button>
          </div>
        `;
      }).join('')
    : `<p class="muted" style="margin:4px 0 0;font-size:11px;">${escapeHtml(tr('No paired devices saved yet. Enable "Remember paired device" during QR pairing to add one.'))}</p>`;

  const lanDiscoveryCard = `
    <div class="card">
      <div class="row" style="justify-content:space-between;align-items:center;">
        <strong>${escapeHtml(tr('LAN Peer Discovery (Opt-In)'))}</strong>
        <span class="badge-pill ${peerSnap.discovery_active ? 'badge-ok' : ''}" style="font-size:10px;">${escapeHtml(peerSnap.discovery_active ? tr('Active') : tr('Off'))}</span>
      </div>
      <p class="muted" style="margin:2px 0 4px;font-size:11px;">${escapeHtml(tr('Strictly opt-in. Runs only while this Sync panel is open and shuts down immediately when closed.'))}</p>
      <label class="switch-row">
        <span>${escapeHtml(tr('Discover remembered devices on Wi-Fi'))}</span>
        <input id="sync-lan-discovery" type="checkbox" ${peerSnap.lan_discovery_enabled ? 'checked' : ''} />
      </label>
      <div style="margin-top:4px;">
        <div class="muted" style="font-size:11px;font-weight:600;margin-bottom:2px;">${escapeHtml(tr('Paired Devices'))}</div>
        ${pairedCardsHtml}
      </div>
    </div>
  `;

  if (!session) {
    body.innerHTML = `
      <div class="card">
        <strong>${escapeHtml(tr('Sync PC & Phone Over Local Wi-Fi'))}</strong>
        <p class="muted">100% peer-to-peer over your home Wi-Fi with one-time <strong>AES-256-GCM</strong> encryption. Zero cloud servers, zero accounts, auto-closes immediately after syncing.</p>
        <label class="switch-row">
          <span>${escapeHtml(tr('Bookmarks'))}</span>
          <input id="sync-inc-bm" type="checkbox" checked />
        </label>
        <label class="switch-row">
          <span>${escapeHtml(tr('Open Tabs (lazy-loaded on peer)'))}</span>
          <input id="sync-inc-tabs" type="checkbox" checked />
        </label>
        <label class="switch-row">
          <span>${escapeHtml(tr('Passwords & 2FA Vault'))} ${st.unlocked ? '(Unlocked ✓)' : '(Unlock Vault first)'}</span>
          <input id="sync-inc-pwd" type="checkbox" ${st.unlocked ? '' : 'disabled'} />
        </label>
        <label class="switch-row">
          <span>${escapeHtml(tr('Remember paired device for LAN re-sync'))}</span>
          <input id="sync-remember-peer" type="checkbox" />
        </label>
        ${!st.unlocked ? '<button id="btn-sync-open-vault" class="btn-ghost btn-sm">Unlock Vault to Sync Passwords</button>' : ''}
        <div id="sync-err" class="err-text"></div>
        <button id="btn-sync-start" class="btn-primary">${escapeHtml(tr('Start QR Pairing Session'))}</button>
      </div>
      ${lanDiscoveryCard}
      ${lastSyncEvent ? `
        <div class="card">
          <strong>${escapeHtml(tr('Last Sync Result'))}</strong>
          <p class="${lastSyncEvent.status === 'completed' ? 'ok-text' : 'muted'}" style="margin:0;">${escapeHtml(lastSyncEvent.message)}</p>
        </div>
      ` : ''}
    `;
    const vBtn = document.getElementById('btn-sync-open-vault');
    if (vBtn) vBtn.addEventListener('click', () => togglePanel('vault'));
    document.getElementById('btn-sync-start').addEventListener('click', async () => {
      const includeBookmarks = document.getElementById('sync-inc-bm').checked;
      const includeTabs = document.getElementById('sync-inc-tabs').checked;
      const includePasswords = document.getElementById('sync-inc-pwd').checked;
      const rememberPeer = !!document.getElementById('sync-remember-peer')?.checked;
      if (!includeBookmarks && !includeTabs && !includePasswords) {
        document.getElementById('sync-err').textContent = 'Select at least one item to sync.';
        return;
      }
      try {
        lastSyncEvent = null;
        await invoke('local_sync_start', { includeBookmarks, includePasswords, includeTabs, rememberPeer });
        renderLocalSyncPanel(titleEl, body);
      } catch (e) {
        document.getElementById('sync-err').textContent = String(e);
      }
    });
  } else {
    const svg = window.MoonQR ? window.MoonQR.toSvg(session.qr_uri, 236) : '';
    const selectedTags = [
      session.include_bookmarks ? tr('Bookmarks') : null,
      session.include_tabs ? tr('Tabs') : null,
      session.include_passwords ? tr('Passwords + 2FA') : null,
    ].filter(Boolean).join(' · ');

    body.innerHTML = `
      <div class="card" style="align-items:center;text-align:center;">
        <span class="badge-pill badge-ok">E2E Encrypted · Listening on LAN</span>
        <p class="muted" style="margin:2px 0 0;">Scan with your phone's Camera or MoonBrowser Android → Local Wi-Fi Sync:</p>
        <div style="background:#ffffff;padding:10px;border-radius:10px;display:inline-block;">${svg}</div>
        <div class="muted" style="font-size:11px;">Syncing: <strong>${escapeHtml(selectedTags)}</strong></div>
        <div class="muted" style="font-size:11px;">Local address: <code>${escapeHtml(session.lan_ip)}:${session.port}</code> (auto-closes in 3 min)</div>
        <div class="row" style="width:100%;">
          <button id="btn-sync-copy-code" class="btn-secondary btn-sm" style="flex:1;">Copy Pairing Code</button>
          <button id="btn-sync-stop" class="btn-danger btn-sm">Stop</button>
        </div>
      </div>
      ${lanDiscoveryCard}
    `;
    document.getElementById('btn-sync-copy-code').addEventListener('click', () => {
      copySensitiveText(session.pairing_code, 'Pairing code');
    });
    document.getElementById('btn-sync-stop').addEventListener('click', async () => {
      await invoke('local_sync_stop');
      showToast(tr('Local Wi-Fi Sync stopped'));
      renderLocalSyncPanel(titleEl, body);
    });
  }

  // Bind LAN Peer Discovery toggle & Paired Device actions
  const lanToggle = document.getElementById('sync-lan-discovery');
  if (lanToggle) {
    lanToggle.addEventListener('change', async () => {
      try {
        await invoke('local_sync_set_lan_discovery', { enabled: lanToggle.checked });
        if (lanToggle.checked) {
          await invoke('local_sync_discovery_start');
        } else {
          await invoke('local_sync_discovery_stop');
        }
        renderLocalSyncPanel(titleEl, body);
      } catch (e) {
        showToast(String(e));
      }
    });
  }
  body.querySelectorAll('.btn-sync-forget').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const id = btn.getAttribute('data-peer');
      if (!id) return;
      await invoke('local_sync_forget_peer', { deviceId: id });
      showToast(tr('Paired device forgotten'));
      renderLocalSyncPanel(titleEl, body);
    });
  });
  body.querySelectorAll('.btn-sync-resync').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const id = btn.getAttribute('data-peer');
      if (!id) return;
      const includeBookmarks = document.getElementById('sync-inc-bm') ? document.getElementById('sync-inc-bm').checked : true;
      const includeTabs = document.getElementById('sync-inc-tabs') ? document.getElementById('sync-inc-tabs').checked : true;
      const includePasswords = document.getElementById('sync-inc-pwd') ? document.getElementById('sync-inc-pwd').checked : false;
      try {
        lastSyncEvent = null;
        await invoke('local_sync_resync_peer', { deviceId: id, includeBookmarks, includePasswords, includeTabs });
        showToast(tr('Listening for paired device re-sync...'));
        renderLocalSyncPanel(titleEl, body);
      } catch (e) {
        showToast(String(e));
      }
    });
  });
}

async function renderQrPanel(titleEl, body) {
  titleEl.textContent = 'Page QR Code';
  await ensureQrLoaded();
  const tab = activeTab();
  const rawUrl = (tab && tab.url && tab.url.startsWith('http')) ? tab.url : 'https://www.google.com';
  const clean = await invoke('clean_url', { url: rawUrl });
  const svg = window.MoonQR ? window.MoonQR.toSvg(clean, 230) : '';
  body.innerHTML = `
    <div class="card" style="align-items:center;text-align:center;">
      <p class="muted">Scan with your phone to open this page (tracking params stripped):</p>
      <div style="background:#fff;padding:10px;border-radius:10px;display:inline-flex;">${svg}</div>
      <div class="list-item-sub" style="max-width:100%;word-break:break-all;white-space:normal;">${escapeHtml(clean)}</div>
      <button id="btn-qr-copy" class="btn-primary btn-sm">Copy Clean URL</button>
    </div>
  `;
  document.getElementById('btn-qr-copy').addEventListener('click', () => {
    navigator.clipboard.writeText(clean);
    showToast(tr('Clean URL copied'));
  });
}

// --- Password Vault Panel (with On-Demand HIBP k-Anonymity Breach Check) ---

function estimatePasswordStrength(pw) {
  if (!pw) return { label: 'Empty', pct: 0, cls: 'str-weak', bits: 0 };
  let pool = 0;
  if (/[a-z]/.test(pw)) pool += 26;
  if (/[A-Z]/.test(pw)) pool += 26;
  if (/[0-9]/.test(pw)) pool += 10;
  if (/[^a-zA-Z0-9]/.test(pw)) pool += 28;
  const bits = Math.round(pw.length * Math.log2(Math.max(pool, 10)));
  if (pw.length < 8 || bits < 40) return { label: 'Weak', pct: 25, cls: 'str-weak', bits };
  if (bits < 60) return { label: 'Fair', pct: 50, cls: 'str-fair', bits };
  if (bits < 85) return { label: 'Strong', pct: 78, cls: 'str-strong', bits };
  return { label: 'Very Strong', pct: 100, cls: 'str-great', bits };
}

function formatTotpDisplay(code) {
  if (!code) return '------';
  if (code.length === 6) return `${code.slice(0, 3)} ${code.slice(3)}`;
  if (code.length === 8) return `${code.slice(0, 4)} ${code.slice(4)}`;
  return code;
}

async function renderVaultPanel(titleEl, body) {
  stopControlPolling();
  titleEl.textContent = tr('Password Vault');
  const st = await invoke('vault_status');
  if (snapshot) snapshot.vault_status = st;

  if (!st.initialized) {
    body.innerHTML = `
      <div class="card">
        <h3>Create Encrypted Vault</h3>
        <p class="muted">AES-256-GCM encrypted locally with Argon2id key derivation. Never leaves your device.</p>
        <label class="field-label">Master Password (min 8 chars)</label>
        <input id="v-create-pw1" type="password" placeholder="Master password" />
        <label class="field-label">Confirm Master Password</label>
        <input id="v-create-pw2" type="password" placeholder="Confirm password" />
        <div id="v-err" class="err-text"></div>
        <button id="btn-v-create" class="btn-primary">Create Vault</button>
      </div>
    `;
    document.getElementById('btn-v-create').addEventListener('click', async () => {
      const p1 = document.getElementById('v-create-pw1').value;
      const p2 = document.getElementById('v-create-pw2').value;
      const err = document.getElementById('v-err');
      if (p1 !== p2) { err.textContent = 'Passwords do not match.'; return; }
      try {
        await invoke('vault_create', { masterPassword: p1 });
        showToast(tr('Password vault created & unlocked'));
        if (pendingSavePwd) await savePendingPasswordNow();
        renderVaultPanel(titleEl, body);
      } catch (e) {
        err.textContent = String(e);
      }
    });
    return;
  }

  if (!st.unlocked) {
    body.innerHTML = `
      <div class="card">
        <h3>Unlock Vault</h3>
        <label class="field-label">Master Password</label>
        <input id="v-unlock-pw" type="password" placeholder="Enter master password" />
        <div id="v-err" class="err-text"></div>
        <button id="btn-v-unlock" class="btn-primary">Unlock</button>
        ${st.windows_hello_enabled ? '<button id="btn-v-hello" class="btn-secondary">Unlock with Windows Hello</button>' : ''}
      </div>
      <div class="card">
        <div class="row-between">
          <strong>Passkeys (WebAuthn)</strong>
          <span class="badge-pill ${st.passkeys_ready ? 'badge-ok' : 'badge-accent'}">
            ${st.passkeys_ready ? `Windows Hello · API v${st.webauthn_api_version || 1}` : 'WebAuthn Ready'}
          </span>
        </div>
        <p class="muted" style="margin:0;">Native passkey &amp; security-key sign-in passes directly through Windows Hello without extensions.</p>
      </div>
    `;
    const doUnlock = async () => {
      const pw = document.getElementById('v-unlock-pw').value;
      try {
        await invoke('vault_unlock', { masterPassword: pw });
        showToast(tr('Vault unlocked'));
        if (pendingSavePwd) await savePendingPasswordNow();
        renderVaultPanel(titleEl, body);
      } catch (e) {
        document.getElementById('v-err').textContent = String(e);
      }
    };
    document.getElementById('btn-v-unlock').addEventListener('click', doUnlock);
    document.getElementById('v-unlock-pw').addEventListener('keydown', (e) => {
      if (e.key === 'Enter') doUnlock();
    });
    const helloBtn = document.getElementById('btn-v-hello');
    if (helloBtn) {
      helloBtn.addEventListener('click', async () => {
        try {
          await invoke('vault_unlock_windows_hello');
          showToast(tr('Unlocked with Windows Hello'));
          if (pendingSavePwd) await savePendingPasswordNow();
          renderVaultPanel(titleEl, body);
        } catch (e) {
          document.getElementById('v-err').textContent = String(e);
        }
      });
    }
    return;
  }

  vaultEntries = await invoke('vault_list');

  if (vaultEditing) {
    const e = vaultEditing;
    body.innerHTML = `
      <div class="card">
        <h3>${e.id ? 'Edit Entry' : 'New Entry'}</h3>
        <label class="field-label">Site Origin / URL</label>
        <input id="ve-origin" type="text" value="${escapeHtml(e.origin)}" placeholder="https://example.com" />
        <label class="field-label">Username / Email</label>
        <input id="ve-user" type="text" value="${escapeHtml(e.username)}" placeholder="user@example.com" />
        <label class="field-label">Password</label>
        <div class="row">
          <input id="ve-pass" type="password" value="${escapeHtml(e.password)}" style="flex:1;font-family:monospace;" />
          <button id="btn-ve-show" class="btn-ghost btn-sm">${escapeHtml(tr('Show'))}</button>
          <button id="btn-ve-gen" class="btn-secondary btn-sm">${escapeHtml(tr('Generate'))}</button>
        </div>
        <div id="ve-strength" class="strength-wrap"></div>
        <label class="field-label">2FA TOTP Secret (optional — Base32 or otpauth:// URI)</label>
        <input id="ve-totp" type="text" value="${escapeHtml(e.totp_secret || '')}" placeholder="JBSWY3DPEHPK3PXP or otpauth://totp/..." style="font-family:monospace;" />
        <label class="field-label">Notes</label>
        <textarea id="ve-notes" rows="2">${escapeHtml(e.notes || '')}</textarea>
        <div id="ve-err" class="err-text"></div>
        <div class="row">
          <button id="btn-ve-save" class="btn-primary">Save</button>
          <button id="btn-ve-cancel" class="btn-ghost">Cancel</button>
        </div>
      </div>
    `;
    const updateEditStrength = () => {
      const pw = document.getElementById('ve-pass').value;
      const stInfo = estimatePasswordStrength(pw);
      const wrap = document.getElementById('ve-strength');
      if (wrap) {
        wrap.innerHTML = `<div class="strength-bar"><div class="strength-fill ${stInfo.cls}" style="width:${stInfo.pct}%;"></div></div><span class="muted">${stInfo.label} (${stInfo.bits} bits)</span>`;
      }
    };
    updateEditStrength();
    document.getElementById('ve-pass').addEventListener('input', updateEditStrength);
    document.getElementById('btn-ve-show').addEventListener('click', () => {
      const field = document.getElementById('ve-pass');
      const show = field.type === 'password';
      field.type = show ? 'text' : 'password';
      document.getElementById('btn-ve-show').textContent = show ? tr('Hide') : tr('Show');
    });
    document.getElementById('btn-ve-gen').addEventListener('click', async () => {
      document.getElementById('ve-pass').value = await invoke('vault_generate_password');
      updateEditStrength();
    });
    document.getElementById('btn-ve-cancel').addEventListener('click', () => {
      vaultEditing = null;
      renderVaultPanel(titleEl, body);
    });
    document.getElementById('btn-ve-save').addEventListener('click', async () => {
      const origin = document.getElementById('ve-origin').value.trim();
      const username = document.getElementById('ve-user').value.trim();
      const password = document.getElementById('ve-pass').value;
      const totpSecret = document.getElementById('ve-totp').value.trim();
      const notes = document.getElementById('ve-notes').value;
      if (!origin || !password) {
        document.getElementById('ve-err').textContent = 'Site URL and password are required.';
        return;
      }
      if (totpSecret) {
        try {
          await invoke('vault_get_totp', { secret: totpSecret });
        } catch (totpErr) {
          document.getElementById('ve-err').textContent = String(totpErr);
          return;
        }
      }
      try {
        await invoke('vault_upsert', { id: e.id || null, origin, username, password, notes, totpSecret });
        vaultEditing = null;
        showToast(tr('Entry saved'));
        renderVaultPanel(titleEl, body);
      } catch (err) {
        document.getElementById('ve-err').textContent = String(err);
      }
    });
    return;
  }

  // Hydrate persistent breach results & compute password reuse map locally
  const pwdUsage = new Map();
  let totalBreached = 0;
  for (const item of vaultEntries) {
    if (typeof item.breached_count === 'number') {
      if (!breachResults[item.id] || !breachResults[item.id].loading) {
        breachResults[item.id] = { loading: false, count: item.breached_count };
      }
      if (item.breached_count > 0) totalBreached += 1;
    }
    if (item.password) {
      pwdUsage.set(item.password, (pwdUsage.get(item.password) || 0) + 1);
    }
  }

  const curUrl = activeTab()?.url || '';
  body.innerHTML = `
    <div class="row-wrap">
      <button id="btn-v-add" class="btn-primary btn-sm">+ Add</button>
      <button id="btn-v-gen-open" class="btn-secondary btn-sm">Generator</button>
      <button id="btn-v-breach-all" class="btn-secondary btn-sm" title="On-demand HIBP k-anonymity check (sends only first 5 SHA-1 chars)">Check Breaches</button>
      <button id="btn-v-csv" class="btn-secondary btn-sm" title="Import passwords from standard browser or password manager CSV">Import CSV</button>
      <button id="btn-v-export" class="btn-secondary btn-sm">Export</button>
      <button id="btn-v-import" class="btn-secondary btn-sm">Import</button>
      <button id="btn-v-lock" class="btn-ghost btn-sm">Lock</button>
    </div>

    ${totalBreached > 0 ? `
      <div class="card breach-alert-card" role="alert">
        <div class="row-between">
          <strong>⚠ Breach Alert</strong>
          <span class="badge-pill badge-danger">${totalBreached} compromised</span>
        </div>
        <p class="muted" style="margin:0;">${totalBreached} saved password${totalBreached > 1 ? 's were' : ' was'} found in known data breaches. Edit &amp; rotate them with the Generator.</p>
      </div>
    ` : ''}

    <div class="card">
      <div class="row-between">
        <span><strong>Passkeys</strong> (WebAuthn)</span>
        <span class="badge-pill ${st.passkeys_ready ? 'badge-ok' : 'badge-accent'}">
          ${st.passkeys_ready ? `Windows Hello · API v${st.webauthn_api_version || 1}` : 'WebAuthn Ready'}
        </span>
      </div>
      <div class="row-between" style="margin-top:2px;">
        <span class="muted">Native passthrough via Windows Hello &amp; security keys</span>
        <button id="btn-v-test-passkey" class="btn-ghost btn-sm">Test</button>
      </div>
      ${st.windows_hello_available ? `
        <div class="switch-row" style="margin-top:6px;padding-top:6px;border-top:1px solid var(--border);">
          <span>Windows Hello Vault Unlock</span>
          <button id="btn-v-toggle-hello" class="btn-secondary btn-sm">
            ${st.windows_hello_enabled ? 'Disable' : 'Enable'}
          </button>
        </div>
      ` : ''}
    </div>

    <div id="pwd-gen-box" class="card hidden">
      <div class="row-between">
        <strong>Password Generator</strong>
        <button id="btn-gen-close" class="btn-ghost btn-sm" aria-label="Close generator">✕</button>
      </div>
      <div class="row-wrap">
        <button id="btn-gen-mode-pwd" class="btn-primary btn-sm">Password</button>
        <button id="btn-gen-mode-phrase" class="btn-secondary btn-sm">Passphrase</button>
      </div>
      <div class="row">
        <input id="gen-out" type="text" readonly style="flex:1;font-family:monospace;" aria-label="Generated password" />
        <button id="btn-gen-copy" class="btn-secondary btn-sm">Copy</button>
      </div>
      <div id="gen-strength" class="strength-wrap"></div>
      <div id="gen-pwd-opts">
        <div class="row-between">
          <label class="muted">Length: <span id="gen-len-val">20</span></label>
          <input id="gen-len" type="range" min="8" max="64" value="20" style="width:160px;" />
        </div>
        <div class="row-wrap muted" style="margin-top:4px;">
          <label><input type="checkbox" id="gen-up" checked /> A-Z</label>
          <label><input type="checkbox" id="gen-lo" checked /> a-z</label>
          <label><input type="checkbox" id="gen-dg" checked /> 0-9</label>
          <label><input type="checkbox" id="gen-sy" checked /> !@#</label>
        </div>
      </div>
      <div id="gen-phrase-opts" class="hidden">
        <div class="row-between">
          <label class="muted">Words: <span id="gen-words-val">4</span></label>
          <input id="gen-words" type="range" min="3" max="8" value="4" style="width:160px;" />
        </div>
        <div class="row-wrap muted" style="margin-top:4px;align-items:center;">
          <label><input type="checkbox" id="gen-ph-cap" checked /> Capitalize</label>
          <label><input type="checkbox" id="gen-ph-num" checked /> Include Number</label>
          <select id="gen-ph-sep" style="width:auto;padding:2px 6px;">
            <option value="-">${escapeHtml(tr('Hyphen (-)'))}</option>
            <option value="_">${escapeHtml(tr('Underscore (_)'))}</option>
            <option value=".">${escapeHtml(tr('Dot (.)'))}</option>
            <option value=" ">${escapeHtml(tr('Space'))}</option>
          </select>
        </div>
      </div>
      <button id="btn-gen-refresh" class="btn-primary btn-sm">Regenerate</button>
    </div>

    <div id="vault-transfer-box" class="card hidden"></div>

    <input id="v-search" type="text" value="${escapeHtml(vaultSearch)}" placeholder="${escapeHtml(tr('Search saved logins...'))}" aria-label="${escapeHtml(tr('Search saved logins...'))}" />
    <div id="v-entries" style="display:flex;flex-direction:column;gap:8px;"></div>
  `;

  document.getElementById('btn-v-add').addEventListener('click', () => {
    let origin = '';
    try {
      const parsed = new URL(curUrl);
      if (parsed.protocol === 'http:' || parsed.protocol === 'https:') origin = parsed.origin;
    } catch (_) {}
    vaultEditing = { id: null, origin, username: '', password: '', notes: '', totp_secret: '' };
    renderVaultPanel(titleEl, body);
  });

  document.getElementById('btn-v-test-passkey').addEventListener('click', () => {
    invoke('new_tab', { url: 'https://webauthn.io', incognito: false }).then(applySnapshot);
    showToast('Opened webauthn.io to test Windows Hello passkeys');
  });

  document.getElementById('btn-v-csv').addEventListener('click', async () => {
    const picked = await dialog.open({
      multiple: false,
      filters: [{ name: 'Password CSV Export', extensions: ['csv'] }],
    });
    if (!picked) return;
    try {
      const res = await invoke('import_passwords_csv', { path: picked });
      showToast(`Imported ${res.imported} login(s) (${res.skipped_duplicates} duplicate skipped)`);
      renderVaultPanel(titleEl, body);
    } catch (e) {
      showToast(String(e));
    }
  });

  document.getElementById('btn-v-lock').addEventListener('click', async () => {
    stopControlPolling();
    clearSensitiveClipboardNow();
    breachResults = {};
    totpCodes = {};
    await invoke('vault_lock');
    showToast(tr('Vault locked'));
    renderVaultPanel(titleEl, body);
  });

  const helloToggle = document.getElementById('btn-v-toggle-hello');
  if (helloToggle) {
    helloToggle.addEventListener('click', async () => {
      try {
        await invoke('vault_set_windows_hello', { enable: !st.windows_hello_enabled });
        showToast(st.windows_hello_enabled ? 'Windows Hello disabled' : 'Windows Hello enabled');
        renderVaultPanel(titleEl, body);
      } catch (e) {
        showToast(String(e));
      }
    });
  }

  let genMode = 'password';
  const genBox = document.getElementById('pwd-gen-box');
  const runGen = async () => {
    let pw = '';
    if (genMode === 'passphrase') {
      const wordCount = parseInt(document.getElementById('gen-words').value, 10) || 4;
      document.getElementById('gen-words-val').textContent = String(wordCount);
      pw = await invoke('vault_generate_password', {
        options: {
          mode: 'passphrase',
          word_count: wordCount,
          separator: document.getElementById('gen-ph-sep').value || '-',
          uppercase: document.getElementById('gen-ph-cap').checked,
          include_number: document.getElementById('gen-ph-num').checked,
        },
      });
    } else {
      const length = parseInt(document.getElementById('gen-len').value, 10) || 20;
      document.getElementById('gen-len-val').textContent = String(length);
      pw = await invoke('vault_generate_password', {
        options: {
          mode: 'password',
          length,
          uppercase: document.getElementById('gen-up').checked,
          lowercase: document.getElementById('gen-lo').checked,
          digits: document.getElementById('gen-dg').checked,
          symbols: document.getElementById('gen-sy').checked,
        },
      });
    }
    document.getElementById('gen-out').value = pw;
    const stInfo = estimatePasswordStrength(pw);
    const wrap = document.getElementById('gen-strength');
    if (wrap) {
      wrap.innerHTML = `<div class="strength-bar"><div class="strength-fill ${stInfo.cls}" style="width:${stInfo.pct}%;"></div></div><span class="muted">${stInfo.label} (${stInfo.bits} bits)</span>`;
    }
  };
  document.getElementById('btn-gen-mode-pwd').addEventListener('click', () => {
    genMode = 'password';
    document.getElementById('btn-gen-mode-pwd').className = 'btn-primary btn-sm';
    document.getElementById('btn-gen-mode-phrase').className = 'btn-secondary btn-sm';
    document.getElementById('gen-pwd-opts').classList.remove('hidden');
    document.getElementById('gen-phrase-opts').classList.add('hidden');
    runGen();
  });
  document.getElementById('btn-gen-mode-phrase').addEventListener('click', () => {
    genMode = 'passphrase';
    document.getElementById('btn-gen-mode-phrase').className = 'btn-primary btn-sm';
    document.getElementById('btn-gen-mode-pwd').className = 'btn-secondary btn-sm';
    document.getElementById('gen-phrase-opts').classList.remove('hidden');
    document.getElementById('gen-pwd-opts').classList.add('hidden');
    runGen();
  });
  document.getElementById('btn-v-gen-open').addEventListener('click', () => {
    genBox.classList.toggle('hidden');
    if (!genBox.classList.contains('hidden')) runGen();
  });
  document.getElementById('btn-gen-close').addEventListener('click', () => genBox.classList.add('hidden'));
  document.getElementById('btn-gen-refresh').addEventListener('click', runGen);
  document.getElementById('gen-len').addEventListener('input', runGen);
  document.getElementById('gen-words').addEventListener('input', runGen);
  document.getElementById('gen-ph-sep').addEventListener('change', runGen);
  for (const id of ['gen-up', 'gen-lo', 'gen-dg', 'gen-sy', 'gen-ph-cap', 'gen-ph-num']) {
    document.getElementById(id).addEventListener('change', runGen);
  }
  document.getElementById('btn-gen-copy').addEventListener('click', () => {
    copySensitiveText(document.getElementById('gen-out').value, 'Generated password');
  });

  const txBox = document.getElementById('vault-transfer-box');
  document.getElementById('btn-v-export').addEventListener('click', () => {
    txBox.classList.remove('hidden');
    txBox.innerHTML = `
      <strong>Export Encrypted Vault (.moonvault)</strong>
      <p class="muted">Transfer securely to MoonBrowser on Android or backup.</p>
      <input id="tx-pw" type="password" placeholder="Export passphrase (min 8 chars)" />
      <div id="tx-err" class="err-text"></div>
      <div class="row">
        <button id="tx-go" class="btn-primary btn-sm">Choose File & Export</button>
        <button id="tx-cancel" class="btn-ghost btn-sm">Cancel</button>
      </div>
    `;
    document.getElementById('tx-cancel').addEventListener('click', () => txBox.classList.add('hidden'));
    document.getElementById('tx-go').addEventListener('click', async () => {
      const pw = document.getElementById('tx-pw').value;
      if (pw.length < 8) { document.getElementById('tx-err').textContent = 'Min 8 characters.'; return; }
      const dest = await dialog.save({
        defaultPath: 'moonbrowser-backup.moonvault',
        filters: [{ name: 'MoonBrowser Vault', extensions: ['moonvault'] }],
      });
      if (!dest) return;
      try {
        await invoke('vault_export', { path: dest, exportPassword: pw });
        txBox.classList.add('hidden');
        showToast(tr('Encrypted vault exported'));
      } catch (e) {
        document.getElementById('tx-err').textContent = String(e);
      }
    });
  });

  document.getElementById('btn-v-import').addEventListener('click', () => {
    txBox.classList.remove('hidden');
    txBox.innerHTML = `
      <strong>Import Encrypted Vault (.moonvault)</strong>
      <p class="muted">Merges entries from Windows or Android MoonBrowser export.</p>
      <input id="tx-pw" type="password" placeholder="File passphrase" />
      <div id="tx-err" class="err-text"></div>
      <div class="row">
        <button id="tx-go" class="btn-primary btn-sm">Choose File & Import</button>
        <button id="tx-cancel" class="btn-ghost btn-sm">Cancel</button>
      </div>
    `;
    document.getElementById('tx-cancel').addEventListener('click', () => txBox.classList.add('hidden'));
    document.getElementById('tx-go').addEventListener('click', async () => {
      const pw = document.getElementById('tx-pw').value;
      const src = await dialog.open({
        multiple: false,
        filters: [{ name: 'MoonBrowser Vault', extensions: ['moonvault'] }],
      });
      if (!src) return;
      try {
        const count = await invoke('vault_import', { path: src, importPassword: pw });
        txBox.classList.add('hidden');
        showToast(`Imported ${count} entries`);
        renderVaultPanel(titleEl, body);
      } catch (e) {
        document.getElementById('tx-err').textContent = String(e);
      }
    });
  });

  async function checkOneBreach(item) {
    breachResults[item.id] = { loading: true };
    renderList();
    try {
      const count = await invoke('vault_check_breach', { password: item.password, entryId: item.id });
      breachResults[item.id] = { loading: false, count };
      item.breached_count = count;
    } catch (e) {
      breachResults[item.id] = { loading: false, error: String(e) };
    }
    renderList();
  }

  document.getElementById('btn-v-breach-all').addEventListener('click', async () => {
    showToast('Checking passwords via HIBP k-anonymity...');
    for (const item of vaultEntries) {
      await checkOneBreach(item);
    }
    renderVaultPanel(titleEl, body);
  });

  const hasTotpEntries = vaultEntries.some(e => e.totp_secret && e.totp_secret.trim().length > 0);
  if (hasTotpEntries) {
    try {
      totpCodes = await invoke('vault_get_all_totp');
    } catch (_) {
      totpCodes = {};
    }
  } else {
    totpCodes = {};
  }

  const updateTotpDomInPlace = async () => {
    if (openPanel !== 'vault') { stopControlPolling(); return; }
    try {
      totpCodes = await invoke('vault_get_all_totp');
    } catch (_) { return; }
    for (const [entryId, tc] of Object.entries(totpCodes)) {
      const codeEl = document.querySelector(`[data-totp-code="${CSS.escape(entryId)}"]`);
      const timerEl = document.querySelector(`[data-totp-timer="${CSS.escape(entryId)}"]`);
      if (codeEl) codeEl.textContent = formatTotpDisplay(tc.code);
      if (timerEl) {
        timerEl.textContent = `${tc.remaining_secs}s`;
        timerEl.classList.toggle('totp-expiring', tc.remaining_secs <= 5);
      }
    }
  };

  const renderList = () => {
    const q = vaultSearch.trim().toLowerCase();
    const filtered = vaultEntries.filter(e =>
      !q || (e.domain || '').toLowerCase().includes(q) || (e.username || '').toLowerCase().includes(q) || (e.origin || '').toLowerCase().includes(q) || (e.notes || '').toLowerCase().includes(q)
    );
    const listEl = document.getElementById('v-entries');
    if (!listEl) return;
    if (vaultEntries.length === 0) {
      listEl.innerHTML = `<p class="muted">${escapeHtml(tr('No saved logins yet.'))}</p>`;
      return;
    }
    if (filtered.length === 0) {
      listEl.innerHTML = `<p class="muted">${escapeHtml(tr('No saved passwords match.'))}</p>`;
      return;
    }
    listEl.innerHTML = '';
    for (const item of filtered) {
      const br = breachResults[item.id];
      const badges = [];
      if (br) {
        if (br.loading) badges.push('<span class="badge-pill badge-accent">Checking…</span>');
        else if (br.error) badges.push(`<span class="badge-pill badge-warn" title="${escapeHtml(br.error)}">Check failed</span>`);
        else if (br.count > 0) badges.push(`<span class="badge-pill badge-danger">⚠ Breached (${br.count.toLocaleString()})</span>`);
        else badges.push('<span class="badge-pill badge-ok">✓ Safe</span>');
      }
      const strInfo = estimatePasswordStrength(item.password);
      if (strInfo.cls === 'str-weak') badges.push('<span class="badge-pill badge-warn">Weak</span>');
      if ((pwdUsage.get(item.password) || 0) > 1) badges.push('<span class="badge-pill badge-warn">Reused</span>');

      const tc = totpCodes[item.id];
      const totpHtml = (item.totp_secret && item.totp_secret.trim())
        ? `<div class="totp-row">
             <span class="muted">2FA</span>
             <span class="totp-code" data-totp-code="${escapeHtml(item.id)}">${tc ? escapeHtml(formatTotpDisplay(tc.code)) : '------'}</span>
             <span class="totp-timer ${tc && tc.remaining_secs <= 5 ? 'totp-expiring' : ''}" data-totp-timer="${escapeHtml(item.id)}">${tc ? `${tc.remaining_secs}s` : '--'}</span>
             <button class="btn-secondary btn-sm act-copy-totp" style="margin-left:auto;">Copy 2FA</button>
           </div>`
        : '';

      const div = document.createElement('div');
      div.className = 'list-item';
      div.innerHTML = `
        <div class="row-between" style="gap:6px;align-items:flex-start;">
          <div style="min-width:0;flex:1;">
            <div class="list-item-title">${escapeHtml(item.domain || item.origin)}</div>
            <div class="list-item-sub">${escapeHtml(item.username || '(no username)')}</div>
          </div>
          ${badges.length ? `<div class="row-wrap" style="justify-content:flex-end;">${badges.join('')}</div>` : ''}
        </div>
        ${totpHtml}
        <div class="row-wrap" style="margin-top:5px;">
          <button class="btn-primary btn-sm act-fill">Autofill</button>
          <button class="btn-secondary btn-sm act-copy-u">User</button>
          <button class="btn-secondary btn-sm act-copy-p">Pass</button>
          <button class="btn-secondary btn-sm act-hibp">Breach?</button>
          <button class="btn-ghost btn-sm act-edit">Edit</button>
          <button class="btn-danger btn-sm act-del">Del</button>
        </div>
      `;
      div.querySelector('.act-fill').addEventListener('click', () => {
        invoke('vault_autofill_now', { username: item.username, password: item.password });
        showToast(tr('Autofilled credentials'));
      });
      div.querySelector('.act-copy-u').addEventListener('click', () => {
        navigator.clipboard.writeText(item.username);
        showToast(tr('Username copied'));
      });
      div.querySelector('.act-copy-p').addEventListener('click', () => {
        copySensitiveText(item.password, 'Password');
      });
      const totpBtn = div.querySelector('.act-copy-totp');
      if (totpBtn) {
        totpBtn.addEventListener('click', async () => {
          try {
            const fresh = await invoke('vault_get_totp', { secret: item.totp_secret });
            copySensitiveText(fresh.code, `2FA code ${formatTotpDisplay(fresh.code)}`);
          } catch (e) {
            showToast(String(e));
          }
        });
      }
      div.querySelector('.act-hibp').addEventListener('click', () => checkOneBreach(item));
      div.querySelector('.act-edit').addEventListener('click', () => {
        vaultEditing = { ...item };
        renderVaultPanel(titleEl, body);
      });
      div.querySelector('.act-del').addEventListener('click', async (ev) => {
        const btn = ev.currentTarget;
        if (btn.dataset.confirm !== '1') {
          btn.dataset.confirm = '1';
          btn.textContent = tr('Delete?');
          return;
        }
        await invoke('vault_delete', { id: item.id });
        showToast(tr('Entry deleted'));
        renderVaultPanel(titleEl, body);
      });
      listEl.appendChild(div);
    }
  };
  renderList();
  const vaultSearchEl = document.getElementById('v-search');
  vaultSearchEl.addEventListener('input', (e) => {
    vaultSearch = e.target.value;
    renderList();
  });
  vaultSearchEl.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && vaultSearch) {
      e.preventDefault();
      vaultSearch = '';
      vaultSearchEl.value = '';
      renderList();
    }
  });
  vaultSearchEl.focus();

  // Live 1s TOTP countdown ONLY while Vault panel is open AND at least one entry has a TOTP secret
  if (hasTotpEntries && openPanel === 'vault') {
    totpPollTimer = setInterval(updateTotpDomInPlace, 1000);
  }
}

// --- Settings Panel ---

let settingsActiveCat = 'profiles';
let settingsSearchQuery = '';
let settingsPendingCat = null;
let settingsPendingQuery = null;

function openSettingsPage(category, query) {
  if (openPanel) {
    openPanel = null;
    const side = document.getElementById('side-panel');
    if (side) side.classList.add('hidden');
    destroyClosedPanelResources();
  }
  if (category) {
    settingsActiveCat = category;
    settingsPendingCat = category;
  }
  if (typeof query === 'string') {
    settingsSearchQuery = query;
    settingsPendingQuery = query;
  }
  const active = activeTab();
  if (active && active.url === 'moon://settings') {
    const view = document.getElementById('hub-view');
    if (view) {
      hubRenderedKey = '';
      renderFullSettingsPage(view);
    }
    return;
  }
  openInternalPage('moon://settings');
}

function renderFullSettingsPage(view) {
  const s = snapshot.settings;
  const meta = snapshot.adblock_meta || { total_rules: 0, last_updated: 0, loaded_lists: [] };
  const updatedStr = meta.last_updated ? new Date(meta.last_updated * 1000).toLocaleString() : 'Never';
  const win = featIsWindows();
  const mods = s.enabled_mods || [];
  const ghost = Boolean(snapshot.is_ghost_window);

  if (settingsPendingCat) { settingsActiveCat = settingsPendingCat; settingsPendingCat = null; }
  if (settingsPendingQuery !== null) { settingsSearchQuery = settingsPendingQuery; settingsPendingQuery = null; }

  const activeProfiles = Array.isArray(s.active_profiles) ? s.active_profiles : [];
  const customProfiles = Array.isArray(s.custom_profiles) ? s.custom_profiles : [];
  const BUILTIN_PROFILES = [
    { id: 'minimal', ico: '🌙', name: 'Minimal', desc: 'Zero-overhead default baseline with core Privacy & Shields.', pills: ['All Extras Off', '1 GB RAM Budget', 'Fastest Startup'] },
    { id: 'gamer', ico: '🎮', name: 'Gamer', desc: 'Low RAM budget, locked Gaming Hub, and automatic background tab muting.', pills: ['Gaming Hub', '600 MB RAM', 'Game Audio Focus', 'Compact Tabs'] },
    { id: 'ai_hobbyist', ico: '🤖', name: 'AI Hobbyist', desc: 'Locked AI Hub for local models plus one-click Copy Page as Markdown.', pills: ['AI Hub', 'Copy Markdown', 'Split Screen', 'Quick Search'] },
    { id: 'movie_geek', ico: '🎬', name: 'Movie Geek', desc: 'Daily Movie Hub picks, Cinema Lights-Off dimmer, Audio Boost & ad-free video.', pills: ['Movie Hub', 'Cinema Dimmer', 'Audio Boost 200%', 'Video PiP'] },
    { id: 'developer', ico: '💻', name: 'Developer', desc: 'Dark collapsible JSON Formatter, Copy Markdown, compact tabs & full toolbar.', pills: ['JSON Formatter', 'Copy Markdown', 'Compact Tabs', 'Split Screen'] },
    { id: 'focus_reader', ico: '📖', name: 'Focus & Reader', desc: 'Distraction-free Dark Reader Mode, background mute & strict annoyance blocking.', pills: ['Reader Mode', '800 MB RAM', 'Audio Focus', 'No Bookmarks Bar'] },
  ];
  const CUSTOM_FEATURE_LABELS = {
    mod_gaming_hub: '🎮 Gaming Hub',
    mod_ai_hub: '🤖 AI Hub',
    mod_movie_hub: '🎬 Movie Hub',
    cinema_dimmer: 'Cinema Lights-Off Dimmer',
    audio_boost: 'Per-Tab Audio Boost',
    focus_mute_background: 'Game Audio Focus',
    reader_mode: 'Dark Reader Mode Button',
    json_formatter: 'Dark JSON Formatter',
    quick_copy_markdown: 'Copy Page as Markdown',
    compact_tabs: 'Compact Tabs',
    reduce_animations: 'Reduce Animations',
    hide_bookmarks_bar: 'Hide Bookmarks Bar',
    video_pip: 'Video Picture-in-Picture',
    youtube_adblock: 'YouTube Adblock',
    block_popunders: 'Popunder Blocker',
    toolbar_split: 'Split Screen Button',
    toolbar_cmd: 'Command Palette Button',
    toolbar_control: 'Moon Control Button',
    toolbar_copy_clean: 'Copy Clean Link Button',
  };

  const CATS = [
    { id: 'profiles', ico: '🎭', label: 'Profiles' },
    { id: 'general', ico: '⚙', label: 'General' },
    { id: 'appearance', ico: '🎨', label: 'Appearance' },
    { id: 'language', ico: '🌐', label: 'Language' },
    { id: 'performance', ico: '⚡', label: 'Performance & Memory' },
    { id: 'privacy', ico: '🛡', label: 'Privacy & Shields' },
    { id: 'tabs', ico: '🗂', label: 'Tabs & Navigation' },
    { id: 'audio', ico: '🔊', label: 'Audio & Media' },
    { id: 'hubs', ico: '🧩', label: 'Optional Hubs' },
    { id: 'network', ico: '🔐', label: 'Data & Security' },
    { id: 'about', ico: '🌙', label: 'About' },
  ];

  const sw = (id, label, checked, desc = '', kw = '') => `
    <label class="switch-row settings-item" data-keywords="${escapeHtml(kw || label)}">
      <span class="set-lbl">
        <span>${escapeHtml(tr(label))}</span>
        ${desc ? `<span class="set-desc">${escapeHtml(tr(desc))}</span>` : ''}
      </span>
      <input id="${id}" type="checkbox" ${checked ? 'checked' : ''} />
    </label>`;

  view.classList.add('settings-mode');
  view.innerHTML = `
    <div class="settings-page">
      <header class="settings-topbar">
        <div class="settings-brand">
          <span class="settings-brand-ico">⚙</span>
          <h1>${escapeHtml(tr('Settings'))}</h1>
        </div>
        <div class="settings-search-wrap">
          <span class="settings-search-ico">🔍</span>
          <input id="settings-search" type="search" value="${escapeHtml(settingsSearchQuery)}" placeholder="${escapeHtml(tr('Search all settings (privacy, hubs, tabs, audio, theme, RAM)...'))}" aria-label="${escapeHtml(tr('Search settings'))}" autocomplete="off" />
          <button id="btn-settings-search-clear" class="btn-ghost btn-sm ${settingsSearchQuery ? '' : 'hidden'}" aria-label="${escapeHtml(tr('Clear settings search'))}">✕</button>
        </div>
        <div class="settings-topbar-right">
          <span id="settings-saved-pill" class="settings-saved-pill">${escapeHtml(tr('Saved ✓'))}</span>
          <button id="btn-save-settings" class="btn-primary btn-sm">${escapeHtml(tr('Save Settings'))}</button>
        </div>
      </header>

      <div class="settings-layout">
        <nav class="settings-sidebar" aria-label="${escapeHtml(tr('Settings categories'))}">
          ${CATS.map(c => `
            <button class="settings-cat-btn ${settingsActiveCat === c.id ? 'active' : ''}" data-cat="${c.id}">
              <span class="cat-ico">${c.ico}</span>
              <span class="cat-label">${escapeHtml(tr(c.label))}</span>
            </button>`).join('')}
        </nav>

        <section class="settings-content" id="settings-content">
          <div class="settings-content-inner">
            <div id="settings-search-banner" class="settings-search-banner hidden">
              <span id="settings-search-count"></span>
              <button id="btn-settings-search-reset" class="btn-ghost btn-sm">${escapeHtml(tr('Clear search'))}</button>
            </div>
            <div id="settings-no-match" class="settings-empty-state hidden">
              <strong>${escapeHtml(tr('No settings matched your search.'))}</strong>
              <p class="muted" style="margin:6px 0 0;font-size:12.5px;">${escapeHtml(tr('Try searching for privacy, hubs, tabs, theme, audio, RAM, or proxy.'))}</p>
            </div>

            <!-- 0. PROFILES -->
            <div class="settings-section" data-cat="profiles">
              <div class="settings-cat-header">
                <span>🎭</span>
                <h2>${escapeHtml(tr('Profiles'))}</h2>
                <div class="row" style="margin-left:auto;gap:8px;">
                  <button id="btn-import-profile-json" class="btn-ghost btn-sm">📥 ${escapeHtml(tr('Import Profile JSON'))}</button>
                  <button id="btn-create-custom-profile" class="btn-primary btn-sm">＋ ${escapeHtml(tr('Create Custom Profile'))}</button>
                </div>
              </div>

              <div class="card settings-card" data-cat="profiles" data-keywords="profiles minimal gamer ai hobbyist movie geek developer focus reader stackable multi select custom profile extensions modding">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Choose One or Stack Multiple Profiles'))}</strong>
                  <span class="settings-section-tag">${activeProfiles.length === 0 ? escapeHtml(tr('Minimal')) : (activeProfiles.length === 1 ? escapeHtml(tr('1 Active')) : escapeHtml(activeProfiles.length + ' ' + tr('Stacked')))}</span>
                </div>
                <p class="muted" style="font-size:12.5px;margin:0;">${escapeHtml(tr('Turn on one or more profiles to automatically enable their features. Turn everything off for Minimal zero-overhead mode — you can always toggle any individual feature below.'))}</p>
                <div class="profiles-grid" id="profiles-grid">
                  ${BUILTIN_PROFILES.map(p => {
                    const isMin = p.id === 'minimal';
                    const isOn = isMin ? activeProfiles.length === 0 : activeProfiles.includes(p.id);
                    return `<div class="profile-card ${isOn ? 'active' : ''}" data-profile="${p.id}">
                        <div class="profile-card-head">
                          <span class="profile-ico">${p.ico}</span>
                          <div class="profile-title-wrap">
                            <strong>${escapeHtml(tr(p.name))}</strong>
                            ${isOn ? '<span class="profile-badge">' + escapeHtml(tr('Active')) + '</span>' : ''}
                          </div>
                        </div>
                        <p class="profile-desc">${escapeHtml(tr(p.desc))}</p>
                        <div class="profile-pills">${p.pills.map(pl => '<span class="profile-pill">' + escapeHtml(tr(pl)) + '</span>').join('')}</div>
                        <div class="profile-card-foot">
                          ${isMin
                            ? '<button class="btn-secondary btn-sm btn-profile-toggle" data-profile="minimal" data-next="1" ' + (isOn ? 'disabled' : '') + '>' + (isOn ? escapeHtml(tr('Active ✓')) : escapeHtml(tr('Reset to Minimal'))) + '</button>'
                            : '<button class="' + (isOn ? 'btn-secondary' : 'btn-primary') + ' btn-sm btn-profile-toggle" data-profile="' + p.id + '" data-next="' + (isOn ? '0' : '1') + '">' + (isOn ? escapeHtml(tr('Turn Off')) : escapeHtml(tr('Enable Profile'))) + '</button>'
                          }
                        </div>
                      </div>`;
                  }).join('')}
                  ${customProfiles.map(cp => {
                    const isOn = activeProfiles.includes(cp.id);
                    return `<div class="profile-card custom-profile-card ${isOn ? 'active' : ''}" data-profile="${escapeHtml(cp.id)}">
                        <div class="profile-card-head">
                          <span class="profile-ico">${escapeHtml(cp.icon || '✨')}</span>
                          <div class="profile-title-wrap">
                            <strong>${escapeHtml(cp.name)}</strong>
                            <span class="profile-badge custom-tag">${escapeHtml(tr('Custom'))}</span>
                            ${isOn ? '<span class="profile-badge">' + escapeHtml(tr('Active')) + '</span>' : ''}
                          </div>
                        </div>
                        <p class="profile-desc">${escapeHtml(cp.description || tr('Custom feature & extension bundle'))}</p>
                        <div class="profile-pills">
                          ${(cp.features || []).slice(0, 5).map(fk => '<span class="profile-pill">' + escapeHtml(tr(CUSTOM_FEATURE_LABELS[fk] || fk)) + '</span>').join('')}
                          ${(cp.extension_ids || []).length ? '<span class="profile-pill">🧩 ' + cp.extension_ids.length + ' ' + escapeHtml(tr('ext')) + '</span>' : ''}
                          ${cp.ram_limit_mb ? '<span class="profile-pill">' + cp.ram_limit_mb + ' MB RAM</span>' : ''}
                        </div>
                        <div class="profile-card-foot">
                          <button class="${isOn ? 'btn-secondary' : 'btn-primary'} btn-sm btn-profile-toggle" data-profile="${escapeHtml(cp.id)}" data-next="${isOn ? '0' : '1'}">${isOn ? escapeHtml(tr('Turn Off')) : escapeHtml(tr('Enable Profile'))}</button>
                          <div class="row" style="gap:4px;">
                            <button class="btn-ghost btn-sm btn-cp-edit" data-id="${escapeHtml(cp.id)}" title="${escapeHtml(tr('Edit'))}">✎</button>
                            <button class="btn-ghost btn-sm btn-cp-export" data-id="${escapeHtml(cp.id)}" title="${escapeHtml(tr('Export JSON'))}">📤</button>
                            <button class="btn-ghost btn-sm btn-cp-del" data-id="${escapeHtml(cp.id)}" title="${escapeHtml(tr('Delete'))}">🗑</button>
                          </div>
                        </div>
                      </div>`;
                  }).join('')}
                </div>
              </div>

              <div id="custom-profile-builder" class="card cp-builder-card hidden" data-cat="profiles">
                <div class="settings-card-head">
                  <strong id="cp-builder-title">${escapeHtml(tr('Create Custom Profile'))}</strong>
                  <button id="btn-cp-cancel-top" class="btn-ghost btn-sm">✕</button>
                </div>
                <input id="cp-id" type="hidden" value="" />
                <div class="cp-form-grid">
                  <div>
                    <label class="field-label">${escapeHtml(tr('Profile Name'))}</label>
                    <input id="cp-name" type="text" maxlength="48" placeholder="${escapeHtml(tr('e.g. Night Coder, Streamer, Study Mode'))}" />
                  </div>
                  <div>
                    <label class="field-label">${escapeHtml(tr('Icon'))}</label>
                    <input id="cp-icon" type="text" maxlength="8" value="✨" />
                  </div>
                  <div>
                    <label class="field-label">${escapeHtml(tr('RAM Budget (MB, optional)'))}</label>
                    <input id="cp-ram" type="number" min="0" max="8192" step="64" placeholder="1024" />
                  </div>
                </div>
                <label class="field-label">${escapeHtml(tr('Description'))}</label>
                <input id="cp-desc" type="text" maxlength="160" placeholder="${escapeHtml(tr('Short description of what this profile is for'))}" />

                <label class="field-label" style="margin-top:6px;">${escapeHtml(tr('Built-in Features & Hubs'))}</label>
                <div class="cp-checks-grid" id="cp-features-grid">
                  ${Object.entries(CUSTOM_FEATURE_LABELS).map(([k, lbl]) => '<label class="cp-check-pill"><input type="checkbox" class="cp-feat-cb" value="' + k + '" /><span>' + escapeHtml(tr(lbl)) + '</span></label>').join('')}
                </div>

                <div class="row-between" style="margin-top:8px;">
                  <label class="field-label" style="margin:0;">${escapeHtml(tr('Extensions & Mods (Auto-enabled with this profile)'))}</label>
                  <button id="btn-cp-manage-ext" class="btn-ghost btn-sm" type="button">🧩 ${escapeHtml(tr('Manage Extensions'))}</button>
                </div>
                <div class="cp-checks-grid" id="cp-ext-list">
                  <span class="muted" style="font-size:12px;">${escapeHtml(tr('Loading installed extensions…'))}</span>
                </div>

                <div class="row" style="gap:8px;justify-content:flex-end;margin-top:10px;">
                  <button id="btn-cp-cancel" class="btn-ghost btn-sm" type="button">${escapeHtml(tr('Cancel'))}</button>
                  <button id="btn-cp-save" class="btn-primary btn-sm" type="button">${escapeHtml(tr('Save Custom Profile'))}</button>
                </div>
              </div>

              <div class="card settings-card" data-cat="profiles" data-keywords="cinema dimmer lights off audio boost gain game audio focus mute background reader mode json formatter copy markdown zero overhead">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Profile Features (Toggle Individually)'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Zero Cost When Off'))}</span>
                </div>
                <p class="profile-zero-note">${escapeHtml(tr('Disabled features load zero scripts and use zero RAM/CPU.'))}</p>
                ${sw('set-cinema-dimmer', 'Cinema Lights-Off Dimmer (Alt+L)', Boolean(s.cinema_dimmer_enabled), 'Dims the page around video players on demand; click or press Esc to restore.', 'cinema dimmer lights off video movie dark')}
                ${sw('set-audio-boost', 'Per-Tab Audio Boost (100%–200%)', Boolean(s.audio_boost_enabled), 'Adds a volume boost pill in the address bar; attaches Web Audio only above 100%.', 'audio boost volume gain movie sound')}
                ${sw('set-focus-mute', 'Game Audio Focus (Auto-Mute Background Tabs)', Boolean(s.focus_mute_background_enabled), 'Automatically mutes background tabs when switching or playing foreground audio.', 'game audio focus mute background tabs gamer')}
                ${sw('set-reader-mode', 'Dark Reader Mode Button', Boolean(s.reader_mode_enabled), 'Adds a clean dark article Reader Mode toggle in the address bar.', 'reader mode article reading focus')}
                ${sw('set-json-formatter', 'Dark JSON Formatter', Boolean(s.json_formatter_enabled), 'Formats raw JSON pages into a dark collapsible tree with Copy JSON.', 'json formatter developer api tree pretty')}
                ${sw('set-copy-md', 'Copy Page as Markdown', Boolean(s.quick_copy_markdown_enabled), 'Adds a quick address-bar & command-palette action to copy readable page Markdown.', 'copy page markdown ai developer notes')}
              </div>
            </div>
            <!-- 1. GENERAL -->
            <div class="settings-section" data-cat="general">
              <div class="settings-cat-header"><span>⚙</span><h2>${escapeHtml(tr('General'))}</h2></div>
              <div class="card settings-card" data-cat="general" data-keywords="setup default browser import bookmarks passwords welcome tour onboarding">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Setup, Import & Default Browser'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('General'))}</span>
                </div>
                <div class="row-between">
                  <span class="muted" style="font-size:12.5px;">${snapshot.is_default_browser ? escapeHtml(tr('MoonBrowser is your default browser ✓')) : escapeHtml(tr('MoonBrowser is not set as your default browser.'))}</span>
                  <button id="btn-set-default-settings" class="${snapshot.is_default_browser ? 'btn-secondary' : 'btn-primary'} btn-sm" ${snapshot.is_default_browser ? 'disabled' : ''}>
                    ${snapshot.is_default_browser ? escapeHtml(tr('Default ✓')) : escapeHtml(tr('Set as Default'))}
                  </button>
                </div>
                <div class="row" style="gap:8px;">
                  <button id="btn-open-import-wizard" class="btn-secondary btn-sm">${escapeHtml(tr('Import from Other Browsers'))}</button>
                  <button id="btn-open-welcome-wizard" class="btn-ghost btn-sm">${escapeHtml(tr('Welcome Tour'))}</button>
                </div>
              </div>

              <div class="card settings-card" data-cat="general" data-keywords="search engine google duckduckgo bing startpage custom homepage new tab url">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Search & Homepage'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('General'))}</span>
                </div>
                <label class="field-label">${escapeHtml(tr('Default Search Engine'))}</label>
                <select id="set-engine">
                  <option value="google" ${s.search_engine === 'google' ? 'selected' : ''}>Google</option>
                  <option value="duckduckgo" ${s.search_engine === 'duckduckgo' ? 'selected' : ''}>DuckDuckGo</option>
                  <option value="bing" ${s.search_engine === 'bing' ? 'selected' : ''}>Bing</option>
                  <option value="startpage" ${s.search_engine === 'startpage' ? 'selected' : ''}>Startpage</option>
                  <option value="custom" ${s.search_engine === 'custom' ? 'selected' : ''}>${escapeHtml(tr('Custom (%s)'))}</option>
                </select>
                <label class="field-label">${escapeHtml(tr('Custom Search URL (use %s)'))}</label>
                <input id="set-custom-search" type="text" value="${escapeHtml(s.custom_search_url)}" />
                <label class="field-label">${escapeHtml(tr('Homepage / New Tab'))}</label>
                <input id="set-homepage" type="text" value="${escapeHtml(s.homepage)}" />
              </div>

              <div class="card settings-card" data-cat="general" data-keywords="download folder location save ask file path">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Downloads'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('General'))}</span>
                </div>
                <label class="field-label">${escapeHtml(tr('Download folder'))}</label>
                <div class="row" style="gap:6px;">
                  <input id="set-dl-dir" type="text" readonly value="${escapeHtml(s.download_dir || '')}" placeholder="${escapeHtml(tr('System default'))}" style="flex:1;min-width:0;" />
                  <button id="btn-dl-dir" class="btn-secondary btn-sm">${escapeHtml(tr('Choose…'))}</button>
                  <button id="btn-dl-dir-reset" class="btn-ghost btn-sm" title="${escapeHtml(tr('Use default'))}">↺</button>
                </div>
                ${win ? sw('set-dl-ask', 'Ask where to save each file', Boolean(s.ask_download_location), '', 'download save ask location') : ''}
              </div>
            </div>

            <!-- 2. APPEARANCE -->
            <div class="settings-section" data-cat="appearance">
              <div class="settings-cat-header"><span>🎨</span><h2>${escapeHtml(tr('Appearance'))}</h2></div>
              <div class="card settings-card" data-cat="appearance" data-keywords="theme accent color preset dark oled daylight high contrast accessibility scale zoom animations compact">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Theme, Contrast & UI Scale'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Appearance'))}</span>
                </div>
                <div class="theme-swatch-row">
                  <button class="theme-chip ${s.theme_preset === 'moon_purple' ? 'active' : ''}" data-preset="moon_purple" data-accent="#7c8cff">
                    <span class="swatch-dot" style="background:#7c8cff;"></span>Moon Purple
                  </button>
                  <button class="theme-chip ${(s.theme_preset === 'eclipse_red' || s.theme_preset === 'gx_red') ? 'active' : ''}" data-preset="eclipse_red" data-accent="#fa1e4e">
                    <span class="swatch-dot" style="background:#fa1e4e;"></span>Eclipse Red
                  </button>
                  <button class="theme-chip ${(s.theme_preset === 'nebula_teal' || s.theme_preset === 'cyber_teal') ? 'active' : ''}" data-preset="nebula_teal" data-accent="#00e5c0">
                    <span class="swatch-dot" style="background:#00e5c0;"></span>Nebula Teal
                  </button>
                  ${extraThemeChips(s)}
                </div>
                <div class="switch-row settings-item" data-keywords="custom accent color picker">
                  <span>${escapeHtml(tr('Custom Accent Color'))}</span>
                  <input id="set-accent" type="color" aria-label="${escapeHtml(tr('Custom Accent Color'))}" value="${escapeHtml(s.accent_color || '#7c8cff')}" style="width:44px;height:26px;padding:1px;" />
                </div>
                ${sw('set-high-contrast', 'High-Contrast Dark Mode (Accessibility)', Boolean(s.high_contrast), '', 'high contrast accessibility dark')}
                ${sw('set-smooth-anim', 'Smooth UI Animations', s.smooth_animations !== false, 'Turn off for instant transitions with zero animation overhead.', 'animations motion transitions smooth')}
                ${sw('set-compact-tabs', 'Compact Tab Strip', Boolean(s.compact_tabs), 'Fit more tabs on screen with tighter padding.', 'compact tabs dense strip')}
                <label class="field-label">${escapeHtml(tr('UI Scale (Zoom-Aware Toolbar & Panels)'))}</label>
                <select id="set-ui-scale" aria-label="UI scale">
                  <option value="90" ${(s.ui_scale || 100) === 90 ? 'selected' : ''}>${escapeHtml(tr('90% (Compact)'))}</option>
                  <option value="100" ${(s.ui_scale || 100) === 100 ? 'selected' : ''}>${escapeHtml(tr('100% (Default)'))}</option>
                  <option value="110" ${(s.ui_scale || 100) === 110 ? 'selected' : ''}>${escapeHtml(tr('110% (Comfortable)'))}</option>
                  <option value="125" ${(s.ui_scale || 100) === 125 ? 'selected' : ''}>${escapeHtml(tr('125% (Large)'))}</option>
                </select>
              </div>

              <div class="card settings-card" data-cat="appearance" data-keywords="toolbar buttons icons split screen command palette moon control copy clean link shield badge count">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Toolbar Buttons & Indicators'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Appearance'))}</span>
                </div>
                ${sw('set-tb-split', 'Show Split Screen Button', s.show_toolbar_split_btn !== false, '', 'toolbar split screen button')}
                ${sw('set-tb-cmd', 'Show Quick Search & Commands Button', s.show_toolbar_cmd_btn !== false, '', 'toolbar quick search command palette')}
                ${sw('set-tb-control', 'Show Moon Control (RAM/CPU) Button', s.show_toolbar_control_btn !== false, '', 'toolbar moon control ram cpu')}
                ${sw('set-tb-clean', 'Show Copy Clean Link Button in Address Bar', s.show_toolbar_copy_clean_btn !== false, '', 'toolbar copy clean link tracking')}
                ${sw('set-shield-count', 'Show Blocked Count Badge on Shield Icon', s.show_shield_badge_count !== false, '', 'shield badge blocked count')}
              </div>

              <div class="card settings-card" data-cat="appearance" data-keywords="new tab page ntp background image wallpaper clock date greeting shortcuts speed dial customize">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('New Tab Page'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Appearance'))}</span>
                </div>
                ${sw('set-ntp-clock', 'Clock', s.ntp_show_clock !== false, '', 'new tab clock')}
                ${sw('set-ntp-date', 'Date', s.ntp_show_date !== false, '', 'new tab date')}
                ${sw('set-ntp-search', 'Search box', s.ntp_show_search !== false, '', 'new tab search box')}
                ${sw('set-ntp-sd', 'Shortcuts', s.ntp_show_speed_dial !== false, '', 'new tab shortcuts speed dial')}
                ${sw('set-ntp-greet', 'Greeting', Boolean(s.ntp_show_greeting), '', 'new tab greeting')}
                <input id="set-ntp-name" type="text" maxlength="40" placeholder="${escapeHtml(tr('Your name (optional)'))}" value="${escapeHtml(s.ntp_greeting_name || '')}" />
                <label class="field-label">${escapeHtml(tr('Background image'))}</label>
                <div class="row" style="gap:6px;">
                  <button id="btn-ntp-bg" class="btn-secondary btn-sm">${escapeHtml(tr('Choose image…'))}</button>
                  ${s.ntp_bg_enabled ? `<button id="btn-ntp-bg-clear" class="btn-ghost btn-sm">${escapeHtml(tr('Remove'))}</button>` : ''}
                </div>
                <label class="field-label">${escapeHtml(tr('Background dim'))} <span id="ntp-dim-val">${s.ntp_bg_dim ?? 35}%</span></label>
                <input id="set-ntp-dim" type="range" min="0" max="85" step="5" value="${s.ntp_bg_dim ?? 35}" />
              </div>
            </div>

            <!-- 3. LANGUAGE -->
            <div class="settings-section" data-cat="language">
              <div class="settings-cat-header"><span>🌐</span><h2>${escapeHtml(tr('Language'))}</h2></div>
              <div class="card settings-card" data-cat="language" data-keywords="language dil türkçe turkish english español spanish 日本語 japanese 中文 chinese हिन्दी hindi deutsch german français french português portuguese русский russian 한국어 korean italiano italian region">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Language & Region'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Language'))}</span>
                </div>
                <label class="field-label">${escapeHtml(tr('Interface language'))}</label>
                <select id="set-ui-lang" data-no-i18n>
                  ${UI_LANGS.map(([code, name]) => `<option value="${code}" ${uiLangOf(s) === code ? 'selected' : ''}>${escapeHtml(name)}</option>`).join('')}
                </select>
              </div>

              <div class="card settings-card" data-cat="language" data-keywords="translate translation target language online on-device">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Translation'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Language'))}</span>
                </div>
                <label class="field-label">${escapeHtml(tr('Translate Target Language'))}</label>
                <select id="set-tr-lang" data-no-i18n>
                  ${(isUiLang(s.translate_target_lang) ? UI_LANGS : UI_LANGS.concat([[s.translate_target_lang, s.translate_target_lang]])).map(([code, name]) => `<option value="${escapeHtml(code)}" ${s.translate_target_lang === code ? 'selected' : ''}>${escapeHtml(name)} (${escapeHtml(code)})</option>`).join('')}
                </select>
                ${sw('set-tr-online', 'Allow online translation when on-device translation is unavailable', Boolean(s.translate_online_enabled), 'Pages are translated on this device first; nothing leaves your computer unless enabled.', 'translate online fallback')}
              </div>
            </div>

            <!-- 4. PERFORMANCE & MEMORY -->
            <div class="settings-section" data-cat="performance">
              <div class="settings-cat-header"><span>⚡</span><h2>${escapeHtml(tr('Performance & Memory'))}</h2></div>
              <div class="card settings-card" data-cat="performance" data-keywords="performance mode lite custom ram cpu battery memory budget sleep tabs session restore">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Performance Mode & Memory Budget'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Performance & Memory'))}</span>
                </div>
                <div class="seg-row">
                  <button class="seg-btn ${s.perf_mode === 'lite' ? 'active' : ''}" data-perf="lite">${escapeHtml(tr('Lite — lowest RAM & CPU'))}</button>
                  <button class="seg-btn ${s.perf_mode !== 'lite' ? 'active' : ''}" data-perf="custom">${escapeHtml(tr('Custom — your own settings'))}</button>
                </div>
                <label class="field-label">${escapeHtml(tr('Memory Budget (Auto-sleep background tabs above cap)'))}</label>
                <select id="set-ram-limit">
                  <option value="0" ${(s.ram_limit_mb || 0) === 0 ? 'selected' : ''}>${escapeHtml(tr('Off (Manual / Timer Only)'))}</option>
                  <option value="600" ${s.ram_limit_mb === 600 ? 'selected' : ''}>${escapeHtml(tr('600 MB (Ultra Light)'))}</option>
                  <option value="800" ${s.ram_limit_mb === 800 ? 'selected' : ''}>${escapeHtml(tr('800 MB'))}</option>
                  <option value="1024" ${s.ram_limit_mb === 1024 ? 'selected' : ''}>${escapeHtml(tr('1024 MB (1 GB — Default)'))}</option>
                  <option value="1536" ${s.ram_limit_mb === 1536 ? 'selected' : ''}>${escapeHtml(tr('1536 MB (1.5 GB)'))}</option>
                  <option value="2048" ${s.ram_limit_mb === 2048 ? 'selected' : ''}>${escapeHtml(tr('2048 MB (2 GB)'))}</option>
                </select>
                <label class="field-label">${escapeHtml(tr('Auto-sleep inactive tabs after'))}</label>
                <select id="set-sleep">
                  <option value="1" ${s.sleep_timeout_minutes === 1 ? 'selected' : ''}>${escapeHtml(tr('1 minute'))}</option>
                  <option value="3" ${s.sleep_timeout_minutes === 3 ? 'selected' : ''}>${escapeHtml(tr('3 minutes'))}</option>
                  <option value="5" ${s.sleep_timeout_minutes === 5 ? 'selected' : ''}>${escapeHtml(tr('5 minutes (default)'))}</option>
                  <option value="10" ${s.sleep_timeout_minutes === 10 ? 'selected' : ''}>${escapeHtml(tr('10 minutes'))}</option>
                  <option value="15" ${s.sleep_timeout_minutes === 15 ? 'selected' : ''}>${escapeHtml(tr('15 minutes'))}</option>
                  <option value="30" ${s.sleep_timeout_minutes === 30 ? 'selected' : ''}>${escapeHtml(tr('30 minutes'))}</option>
                  <option value="0" ${s.sleep_timeout_minutes === 0 ? 'selected' : ''}>${escapeHtml(tr('Never'))}</option>
                </select>
                ${sw('set-restore-tabs', 'Session restore (lazy-load tabs on startup)', Boolean(s.restore_tabs_on_startup), 'Reopens previous tabs asleep so startup stays instant.', 'session restore startup lazy')}
              </div>
            </div>

            <!-- 5. PRIVACY & SHIELDS -->
            <div class="settings-section" data-cat="privacy">
              <div class="settings-cat-header"><span>🛡</span><h2>${escapeHtml(tr('Privacy & Shields'))}</h2></div>
              <div class="card settings-card" data-cat="privacy" data-keywords="privacy shield adblock tracker malware easyprivacy cookie banner annoyance popunder popup youtube fingerprint farbling tracking url third party amp https safeguard doh dns filter lists">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Trackers, Ads & Privacy Shields'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Privacy & Shields'))}</span>
                </div>
                ${sw('set-adblock', 'Enable Shields (Ads + Trackers)', Boolean(s.adblock_enabled), '', 'adblock shields ads trackers')}
                ${sw('set-easyprivacy', 'EasyPrivacy', Boolean(s.easyprivacy_enabled), '', 'easyprivacy trackers')}
                ${sw('set-priv-lists', 'Privacy & Malware Filter Lists', s.privacy_lists_enabled !== false, '', 'privacy lists malware urlhaus')}
                ${sw('set-cookies', 'Cookie Banners Auto-Reject / Hide', s.cookie_banners_enabled !== false, '', 'cookie banners gdpr')}
                ${sw('set-annoyances', 'Annoyances & Promo Blocker', s.annoyances_enabled !== false, '', 'annoyances promo blocker')}
                ${sw('set-popunders', 'Block Popups & Popunders', s.block_popunders !== false, 'Stops deceptive popunder windows and unwanted ad redirects.', 'popunder popup blocker')}
                ${sw('set-yt-adblock', 'YouTube Ad & Annoyance Blocker', s.youtube_adblock_enabled !== false, 'Removes video ad overlays and skips ad breaks automatically.', 'youtube adblock video ads')}
                ${sw('set-fp', 'Fingerprinting Farbling (Canvas, WebGL, Audio, Fonts)', s.fingerprinting_protection !== false, '', 'fingerprinting canvas webgl farbling')}
                ${sw('set-strip', 'Strip Tracking URL Params & Unwrap Redirects', s.strip_tracking_params !== false, '', 'strip tracking utm params')}
                ${sw('set-3p', 'Block Third-Party Cookies & Partition Storage', s.block_third_party_cookies !== false, '', 'third party cookies partition')}
                ${sw('set-amp', 'Auto-Redirect AMP to Canonical Pages', s.redirect_amp !== false, '', 'amp canonical redirect')}
                ${sw('set-https-only', 'HTTPS-Only Mode (with proceed prompt)', Boolean(s.https_only), '', 'https only secure')}
                ${sw('set-safeguard', 'Moon SafeGuard (Phishing & Malware Protection)', s.safeguard_enabled !== false, 'Blocks known phishing domains, malicious links, and revoked certificates.', 'safeguard phishing malware')}
                ${win ? sw('set-smartscreen', 'Microsoft SmartScreen (opt-in, off by default)', Boolean(s.smartscreen_enabled), 'Optional extra phishing & malware checks. When enabled, visited URLs are sent to Microsoft SmartScreen. Always off in Ghost Windows. Moon SafeGuard already protects locally without sharing URLs.', 'smartscreen microsoft reputation opt-in') : ''}

                <div class="row-between" style="margin-top:4px;">
                  <div>
                    <div class="muted" style="font-size:12px;">Rules loaded: ${meta.total_rules.toLocaleString()} (${(meta.loaded_lists || []).length} lists)</div>
                    <div class="muted" style="font-size:12px;">Last updated: ${escapeHtml(updatedStr)}</div>
                  </div>
                  <button id="btn-upd-lists" class="btn-secondary btn-sm">${escapeHtml(tr('Update Filter Lists Now'))}</button>
                </div>
                <div class="custom-lists-wrap">
                  <div class="row-between">
                    <strong style="font-size:13px;">${escapeHtml(tr('Custom Filter Lists'))}</strong>
                    <button id="btn-refresh-custom-lists" class="btn-secondary btn-sm" ${!(s.custom_filter_lists && s.custom_filter_lists.length) ? 'disabled' : ''}>${escapeHtml(tr('Refresh Lists'))}</button>
                  </div>
                  <div class="muted" style="font-size:11.5px;">${escapeHtml(tr('Add HTTPS filter list URLs (Adblock / EasyList format, max 10 MB). Disabled in Ghost Windows.'))}</div>
                  <div class="custom-list-add-row">
                    <input id="inp-custom-filter-url" type="url" placeholder="https://example.com/filters.txt" autocomplete="off" spellcheck="false" />
                    <button id="btn-add-custom-list" class="btn-primary btn-sm">${escapeHtml(tr('Add List'))}</button>
                  </div>
                  <div class="custom-list-items">
                    ${(s.custom_filter_lists || []).length === 0
                      ? `<div class="muted" style="font-size:11.5px;">${escapeHtml(tr('No custom filter lists added.'))}</div>`
                      : (s.custom_filter_lists || []).map((u) => `<div class="custom-list-item"><span class="custom-list-url" title="${escapeHtml(u)}">${escapeHtml(u)}</span><button class="btn-secondary btn-sm btn-rm-custom-list" data-url="${escapeHtml(u)}">${escapeHtml(tr('Remove'))}</button></div>`).join('')}
                  </div>
                </div>
              </div>

              <!-- Custom DNS (DNS-over-HTTPS · Opt-In) -->
              <div class="card settings-card" data-cat="privacy" data-keywords="dns doh custom dns over https cloudflare quad9 mullvad adguard privacy resolver encrypted">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Custom DNS (DNS-over-HTTPS)'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Opt-In · Off by Default'))}</span>
                </div>
                <p class="muted" style="font-size:12px;margin:0;">${escapeHtml(tr('Encrypt DNS lookups with a trusted DNS-over-HTTPS resolver (strictly opt-in, zero overhead when Off).'))}</p>
                <label class="field-label">${escapeHtml(tr('DNS Provider'))}</label>
                <select id="set-doh">
                  <option value="off" ${(s.doh_provider || 'off') === 'off' ? 'selected' : ''}>${escapeHtml(tr('System Default (Off)'))}</option>
                  <option value="cloudflare" ${s.doh_provider === 'cloudflare' ? 'selected' : ''}>${escapeHtml(tr('Cloudflare (1.1.1.1 DoH)'))}</option>
                  <option value="quad9" ${s.doh_provider === 'quad9' ? 'selected' : ''}>${escapeHtml(tr('Quad9 (9.9.9.9 DoH)'))}</option>
                  <option value="mullvad" ${s.doh_provider === 'mullvad' ? 'selected' : ''}>${escapeHtml(tr('Mullvad (dns.mullvad.net)'))}</option>
                  <option value="adguard" ${s.doh_provider === 'adguard' ? 'selected' : ''}>${escapeHtml(tr('AdGuard DNS (dns.adguard-dns.com)'))}</option>
                  <option value="custom" ${s.doh_provider === 'custom' ? 'selected' : ''}>${escapeHtml(tr('Custom DoH HTTPS URL'))}</option>
                </select>
                <div id="custom-dns-url-wrap" class="${s.doh_provider === 'custom' ? '' : 'hidden'}" style="margin-top:6px;">
                  <label class="field-label">${escapeHtml(tr('Custom DoH Resolver URL (https:// only)'))}</label>
                  <input id="set-custom-dns-url" type="url" placeholder="https://dns.example.com/dns-query" value="${escapeHtml(s.custom_dns_url || '')}" autocomplete="off" spellcheck="false" />
                  <div class="muted" style="font-size:11.5px;margin-top:4px;">${escapeHtml(tr('Must be a public https:// DNS-over-HTTPS endpoint. Private/local addresses are blocked.'))}</div>
                </div>
                ${!win ? `<div class="muted" style="font-size:11.5px;margin-top:4px;">${escapeHtml(tr('On Linux, WebKitGTK uses system DNS; DoH settings are saved for cross-platform sync.'))}</div>` : ''}
                <div id="dns-restart-banner" class="net-restart-banner hidden">
                  <span>⚠ ${escapeHtml(tr('Restart MoonBrowser to apply DNS changes'))}</span>
                  <button id="btn-dns-restart-now" class="btn-secondary btn-sm">${escapeHtml(tr('Restart Now'))}</button>
                </div>
              </div>

              <!-- VPN & Proxy Routing (Opt-In) -->
              <div class="card settings-card" data-cat="privacy" data-keywords="vpn proxy socks5 http https tor bridge bypass leak test ip dns routing network">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('VPN & Proxy Routing'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Opt-In · Off by Default'))}</span>
                </div>
                <p class="muted" style="font-size:12px;margin:0;">${escapeHtml(tr('Route browser traffic through your own VPN, SOCKS5/HTTP proxy, or local Tor bridge — completely opt-in, zero third-party accounts.'))}</p>
                <label class="field-label">${escapeHtml(tr('Proxy Mode'))}</label>
                <select id="set-proxy-mode">
                  <option value="off" ${(s.proxy_mode || 'off') === 'off' ? 'selected' : ''}>${escapeHtml(tr('Off (Direct Connection)'))}</option>
                  <option value="local_socks" ${s.proxy_mode === 'local_socks' ? 'selected' : ''}>${escapeHtml(tr('Local VPN / Tor SOCKS5 Bridge (127.0.0.1)'))}</option>
                  <option value="custom_proxy" ${(s.proxy_mode === 'custom_proxy' || s.proxy_mode === 'socks5' || s.proxy_mode === 'http') ? 'selected' : ''}>${escapeHtml(tr('Custom Proxy (SOCKS5 / HTTP / HTTPS)'))}</option>
                </select>
                <div id="proxy-config-wrap" class="${(s.proxy_mode || 'off') === 'off' ? 'hidden' : ''}" style="display:flex;flex-direction:column;gap:6px;margin-top:6px;">
                  <div id="proxy-scheme-wrap" class="${s.proxy_mode === 'local_socks' ? 'hidden' : ''}">
                    <label class="field-label">${escapeHtml(tr('Proxy Protocol'))}</label>
                    <select id="set-proxy-scheme">
                      <option value="socks5" ${(s.proxy_scheme === 'socks5' || s.proxy_mode === 'socks5' || !s.proxy_scheme) ? 'selected' : ''}>${escapeHtml(tr('SOCKS5 (DNS routed through proxy)'))}</option>
                      <option value="http" ${(s.proxy_scheme === 'http' || s.proxy_mode === 'http') ? 'selected' : ''}>${escapeHtml(tr('HTTP Proxy'))}</option>
                      <option value="https" ${s.proxy_scheme === 'https' ? 'selected' : ''}>${escapeHtml(tr('HTTPS Proxy'))}</option>
                    </select>
                  </div>
                  <div class="row" style="gap:6px;">
                    <input id="set-proxy-host" type="text" placeholder="127.0.0.1" value="${escapeHtml(s.proxy_host || '')}" autocomplete="off" spellcheck="false" style="flex:2;" />
                    <input id="set-proxy-port" type="number" min="1" max="65535" placeholder="9050" value="${s.proxy_port || ''}" style="flex:1;" />
                  </div>
                  <label class="field-label">${escapeHtml(tr('Bypass List (optional, comma-separated)'))}</label>
                  <input id="set-proxy-bypass" type="text" placeholder="localhost,127.0.0.1" value="${escapeHtml(s.proxy_bypass_list || '')}" autocomplete="off" spellcheck="false" />
                </div>
                <div class="row" style="gap:8px;flex-wrap:wrap;margin-top:8px;">
                  <button id="btn-check-ip-dns-leaks" class="btn-secondary btn-sm">🔍 ${escapeHtml(tr('Check IP & DNS Leaks'))}</button>
                  <button id="btn-open-ghost-settings" class="btn-secondary btn-sm">👻 ${escapeHtml(tr('Open Ghost Window (Tor)'))}</button>
                  <button id="btn-save-relaunch" class="btn-secondary btn-sm">${escapeHtml(tr('Save & Restart'))}</button>
                </div>
                <div id="vpn-restart-banner" class="net-restart-banner hidden">
                  <span>⚠ ${escapeHtml(tr('Restart MoonBrowser to apply VPN/Proxy changes'))}</span>
                  <button id="btn-vpn-restart-now" class="btn-secondary btn-sm">${escapeHtml(tr('Restart Now'))}</button>
                </div>
              </div>
            </div>

            <!-- 6. TABS & NAVIGATION -->
            <div class="settings-section" data-cat="tabs">
              <div class="settings-cat-header"><span>🗂</span><h2>${escapeHtml(tr('Tabs & Navigation'))}</h2></div>
              <div class="card settings-card" data-cat="tabs" data-keywords="vertical tabs left rail bookmarks bar switch new tabs links hover previews currency unit converter">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Tabs, Bookmarks & Helpers'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Tabs & Navigation'))}</span>
                </div>
                ${sw('set-vtabs', 'Vertical Tabs (Left Rail)', Boolean(s.vertical_tabs), '', 'vertical tabs sidebar rail')}
                ${sw('set-switch-tabs', 'Switch to new tabs opened from links', s.switch_to_new_tabs !== false, '', 'switch new tabs links background')}
                ${sw('set-bm-bar', 'Show bookmarks bar', Boolean(s.show_bookmarks_bar), '', 'bookmarks bar')}
                ${sw('set-middle-bg', 'Open middle-clicked links in background', s.middle_click_open_in_background !== false, 'Middle-clicking a link or bookmark opens it in a background tab instead of switching away from your current page.', 'middle click background tab stay on current page new window')}
                ${sw('set-hover-prev', 'Tab Hover Previews (OFF by default)', Boolean(s.tab_hover_previews), '', 'tab hover previews')}
                ${sw('set-converter', 'Currency & Unit Selection Converter (OFF by default)', Boolean(s.hover_converter_enabled), '', 'currency unit converter')}
              </div>
            </div>

            <!-- 7. AUDIO & MEDIA -->
            <div class="settings-section" data-cat="audio">
              <div class="settings-cat-header"><span>🔊</span><h2>${escapeHtml(tr('Audio & Media'))}</h2></div>
              <div class="card settings-card" data-cat="audio" data-keywords="audio output speaker headphones device autoplay video sound pip picture in picture tab mute indicator ui sounds">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Audio Output & Media Controls'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Audio & Media'))}</span>
                </div>
                <label class="field-label">${escapeHtml(tr('Default output device'))}</label>
                <div class="row" style="gap:6px;">
                  <select id="set-audio-out" style="flex:1;min-width:0;">
                    <option value="">${escapeHtml(tr('System default'))}</option>
                  </select>
                  <button id="btn-sound-settings" class="btn-secondary btn-sm">${escapeHtml(tr('System sound'))}</button>
                </div>
                ${sw('set-autoplay', 'Block Autoplay Video with Sound', s.block_autoplay_sound !== false, '', 'autoplay video sound mute')}
                ${sw('set-tab-audio', 'Show Tab Audio & Mute Indicators', s.show_tab_audio_indicators !== false, 'Displays speaker/mute buttons on tabs playing sound.', 'tab audio speaker mute indicator')}
                ${sw('set-video-pip', 'Floating Video Picture-in-Picture Button', s.video_pip_enabled !== false, 'Shows a pop-out PiP button when hovering over HTML5 videos.', 'video pip picture in picture')}
                ${sw('set-sounds', 'Subtle UI Sounds (OFF by default)', Boolean(s.ui_sounds_enabled), '', 'ui sounds clicks')}
              </div>
            </div>

            <!-- 8. OPTIONAL HUBS -->
            <div class="settings-section" data-cat="hubs">
              <div class="settings-cat-header"><span>🧩</span><h2>${escapeHtml(tr('Optional Hubs'))}</h2></div>
              <div class="card settings-card" data-cat="hubs" data-keywords="mods optional hubs gaming ai hub deals free games ollama local models locked page">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Gaming Hub & AI Hub'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Optional Hubs'))}</span>
                </div>
                ${ghost
                  ? `<p class="muted" style="font-size:12.5px;">${escapeHtml(tr('Optional hubs are disabled in Ghost Windows for maximum privacy.'))}</p>`
                  : `<p class="muted" style="font-size:12.5px;margin:0;">${escapeHtml(tr('Strictly opt-in (OFF by default, zero RAM/CPU when off). Enabled hubs stay locked on the left of the tab strip as fixed pages — typing a URL opens a new tab so you never lose your hub.'))}</p>
                     <label class="switch-row settings-item" data-keywords="gaming hub free games deals">
                       <span class="set-lbl"><span>🎮 ${escapeHtml(tr('Gaming Hub'))}</span><span class="set-desc">${escapeHtml(tr('Free games, deals, and top releases — locked left-side page.'))}</span></span>
                       <input class="mod-toggle" data-mod="gaming" type="checkbox" ${mods.includes('gaming') ? 'checked' : ''} />
                     </label>
                     <label class="switch-row settings-item" data-keywords="ai hub local ollama models">
                       <span class="set-lbl"><span>🤖 ${escapeHtml(tr('AI Hub'))}</span><span class="set-desc">${escapeHtml(tr('Local AI tools and Ollama chat — locked left-side page.'))}</span></span>
                       <input class="mod-toggle" data-mod="ai" type="checkbox" ${mods.includes('ai') ? 'checked' : ''} />
                     </label>
                     <label class="switch-row settings-item" data-keywords="movie hub daily random picks cinema film trailer">
                       <span class="set-lbl"><span>🎬 ${escapeHtml(tr('Movie Hub'))}</span><span class="set-desc">${escapeHtml(tr('One daily random movie pick from 10 genres — locked left-side page.'))}</span></span>
                       <input class="mod-toggle" data-mod="movies" type="checkbox" ${mods.includes('movies') ? 'checked' : ''} />
                     </label>
                     <div class="row" style="gap:8px;margin-top:4px;">
                       <button id="btn-whats-new" class="btn-ghost btn-sm">✨ ${escapeHtml(tr("What's New"))}</button>
                     </div>`
                }
              </div>
            </div>

            <!-- 9. DATA & SECURITY -->
            <div class="settings-section" data-cat="network">
              <div class="settings-cat-header"><span>🔐</span><h2>${escapeHtml(tr('Data & Security'))}</h2></div>

              <div class="card settings-card" data-cat="network" data-keywords="password vault autofill extensions manage backup restore export import settings json bookmarks html">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Passwords, Extensions & Backup'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Data & Security'))}</span>
                </div>
                ${sw('set-pw-autofill', 'Password Vault Autofill Helper', s.password_autofill_enabled !== false, 'Detects login forms to offer autofill from your local encrypted Vault.', 'password vault autofill login')}
                ${win ? `
                  ${sw('set-ext-on', 'Enable extensions', s.extensions_enabled !== false, '', 'extensions addons')}
                  <div class="row"><button id="btn-manage-ext" class="btn-secondary btn-sm">${escapeHtml(tr('Manage extensions'))}</button></div>
                ` : ''}
                <div class="muted" style="font-size:12px;">${escapeHtml(tr('Settings files never contain passwords, history or cookies.'))}</div>
                <div class="row" style="gap:6px;flex-wrap:wrap;">
                  <button id="btn-set-export" class="btn-secondary btn-sm">${escapeHtml(tr('Export settings'))}</button>
                  <button id="btn-set-import" class="btn-secondary btn-sm">${escapeHtml(tr('Import settings'))}</button>
                  <button id="btn-bm-import2" class="btn-ghost btn-sm">${escapeHtml(tr('Import bookmarks'))}</button>
                  <button id="btn-bm-export2" class="btn-ghost btn-sm">${escapeHtml(tr('Export bookmarks'))}</button>
                  <button id="btn-open-sync-settings" class="btn-secondary btn-sm">📶 ${escapeHtml(tr('Local Wi-Fi Sync (QR)'))}</button>
                </div>
              </div>

              <div class="card settings-card" data-cat="network" data-keywords="containers session isolation tabs cookies work personal shopping banking split screen">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Container Tabs'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Session Isolation'))}</span>
                </div>
                <div class="muted" style="font-size:12px;">${escapeHtml(tr('Each container keeps its own isolated cookies and storage. Right-click the + New Tab button or any link to open a Container Tab — works side-by-side in Split Screen.'))}</div>
                <div id="set-containers-list" style="display:flex;flex-direction:column;gap:6px;">
                  ${(snapshot.containers || []).map(c => {
                    const builtin = ['personal', 'work', 'shopping', 'banking'].includes(c.id);
                    return '<div class="container-list-row">' +
                      '<span style="display:inline-flex;align-items:center;gap:7px;font-size:12.5px;font-weight:600;">' +
                      '<span class="ws-dot" style="background:' + escapeHtml(c.color) + ';"></span>' +
                      '<span>' + escapeHtml((c.icon ? c.icon + ' ' : '') + c.name) + '</span></span>' +
                      (builtin
                        ? '<span class="muted" style="font-size:11px;">' + escapeHtml(tr('Built-in')) + '</span>'
                        : '<button class="btn-ghost btn-sm btn-rm-container" data-cid="' + escapeHtml(c.id) + '">' + escapeHtml(tr('Remove')) + '</button>') +
                      '</div>';
                  }).join('')}
                </div>
                <div class="row" style="gap:6px;margin-top:4px;flex-wrap:wrap;">
                  <input id="inp-new-container-name" type="text" placeholder="${escapeHtml(tr('Custom container name...'))}" style="flex:1;min-width:140px;" />
                  <input id="inp-new-container-color" class="ct-color" type="color" value="#06b6d4" style="width:36px;height:30px;padding:2px;" />
                  <button id="btn-add-container" class="btn-secondary btn-sm">${escapeHtml(tr('Add Container'))}</button>
                </div>
              </div>

              <div class="card settings-card" data-cat="network" data-keywords="userscripts user.js scripts custom javascript inject match">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('Userscripts (.user.js)'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('Extensions & Scripts'))}</span>
                </div>
                <div class="muted" style="font-size:12px;">${escapeHtml(tr('Lightweight scripts that run only on matching http/https pages. Zero overhead when none are enabled; always disabled in Ghost Windows.'))}</div>
                <div class="row" style="gap:6px;flex-wrap:wrap;">
                  <button id="btn-us-import" class="btn-secondary btn-sm">${escapeHtml(tr('Import .user.js File'))}</button>
                  <button id="btn-us-toggle-editor" class="btn-ghost btn-sm">${escapeHtml(tr('Paste / New Script'))}</button>
                </div>
                <div id="us-editor-box" class="hidden" style="display:flex;flex-direction:column;gap:6px;margin-top:6px;">
                  <textarea id="us-source-input" rows="6" spellcheck="false" style="font-family:ui-monospace,Consolas,monospace;font-size:11.5px;padding:8px;border-radius:8px;background:rgba(0,0,0,0.28);color:var(--text);border:1px solid rgba(255,255,255,0.12);" placeholder="// ==UserScript==&#10;// @name        My Script&#10;// @match       https://*.example.com/*&#10;// ==/UserScript==&#10;console.log('Hello');"></textarea>
                  <div class="row" style="gap:6px;">
                    <button id="btn-us-save" class="btn-primary btn-sm">${escapeHtml(tr('Save Userscript'))}</button>
                    <button id="btn-us-cancel" class="btn-ghost btn-sm">${escapeHtml(tr('Cancel'))}</button>
                  </div>
                </div>
                <div id="set-userscripts-list" style="display:flex;flex-direction:column;gap:6px;margin-top:4px;">
                  <span class="muted" style="font-size:12px;">${escapeHtml(tr('Loading userscripts…'))}</span>
                </div>
              </div>
            </div>

            <!-- 10. ABOUT -->
            <div class="settings-section" data-cat="about">
              <div class="settings-cat-header"><span>🌙</span><h2>${escapeHtml(tr('About'))}</h2></div>
              <div class="card settings-card" data-cat="about" data-keywords="updates version about check github release signature">
                <div class="settings-card-head">
                  <strong>${escapeHtml(tr('About & Updates'))}</strong>
                  <span class="settings-section-tag">${escapeHtml(tr('About'))}</span>
                </div>
                <div class="row-between">
                  <span class="muted" style="font-size:12.5px;">MoonBrowser v${escapeHtml(snapshot.app_version || '')} · by birmurat</span>
                  <button id="btn-check-updates" class="btn-secondary btn-sm">${escapeHtml(tr('Check for Updates'))}</button>
                </div>
                <div id="upd-status-box" class="muted" style="font-size:12px;line-height:1.45;">${lastUpdateCheck && lastUpdateCheck.message ? escapeHtml(lastUpdateCheck.message) : escapeHtml(tr('Updates are checked only when you click Check for Updates. Downloads are verified with SHA-256 and Ed25519 signatures before installing.'))}</div>
                <div id="upd-inline-actions" class="upd-inline-actions hidden">
                  <button id="btn-upd-restart" class="btn-primary btn-sm"></button>
                  <button id="btn-upd-release-notes" class="upd-link">${escapeHtml(tr('Release Notes'))}</button>
                </div>
                <div id="upd-inline-progress" class="upd-inline-progress hidden" role="status" aria-live="polite">
                  <div class="upd-bar"><div id="upd-inline-fill"></div></div>
                  <span id="upd-inline-stage" class="muted"></span>
                </div>
                <div id="upd-inline-error" class="upd-inline-error hidden" role="alert">
                  <span id="upd-inline-error-text"></span>
                  <button id="btn-upd-retry" class="btn-secondary btn-sm">${escapeHtml(tr('Retry'))}</button>
                </div>
              </div>
            </div>

          </div>
        </section>
      </div>
    </div>
  `;

  let selectedPreset = s.theme_preset || 'moon_purple';
  const savedPill = view.querySelector('#settings-saved-pill');
  let savedTimer = null;
  const flashSaved = () => {
    if (!savedPill) return;
    savedPill.classList.add('show');
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => savedPill.classList.remove('show'), 1400);
  };

  function collectSettingsForm() {
    const val = (id, d) => { const el = view.querySelector('#' + id); return el ? el.value : d; };
    const chk = (id, d) => { const el = view.querySelector('#' + id); return el ? el.checked : d; };
    return {
      ...s,
      search_engine: val('set-engine', s.search_engine),
      custom_search_url: val('set-custom-search', s.custom_search_url).trim(),
      homepage: val('set-homepage', s.homepage).trim() || 'moon://newtab',
      https_only: chk('set-https-only', s.https_only),
      adblock_enabled: chk('set-adblock', s.adblock_enabled),
      annoyances_enabled: chk('set-annoyances', s.annoyances_enabled),
      easyprivacy_enabled: chk('set-easyprivacy', s.easyprivacy_enabled),
      privacy_lists_enabled: chk('set-priv-lists', s.privacy_lists_enabled),
      cookie_banners_enabled: chk('set-cookies', s.cookie_banners_enabled),
      fingerprinting_protection: chk('set-fp', s.fingerprinting_protection),
      strip_tracking_params: chk('set-strip', s.strip_tracking_params),
      block_third_party_cookies: chk('set-3p', s.block_third_party_cookies),
      redirect_amp: chk('set-amp', s.redirect_amp),
      block_autoplay_sound: chk('set-autoplay', s.block_autoplay_sound),
      doh_provider: val('set-doh', s.doh_provider),
      custom_dns_url: val('set-custom-dns-url', s.custom_dns_url || '').trim(),
      proxy_mode: val('set-proxy-mode', s.proxy_mode),
      proxy_scheme: val('set-proxy-scheme', s.proxy_scheme || 'socks5'),
      proxy_host: val('set-proxy-host', s.proxy_host).trim(),
      proxy_port: Math.max(0, Math.min(65535, parseInt(val('set-proxy-port', s.proxy_port), 10) || 0)),
      proxy_bypass_list: val('set-proxy-bypass', s.proxy_bypass_list || '').trim(),
      sleep_timeout_minutes: parseInt(val('set-sleep', s.sleep_timeout_minutes), 10) || 0,
      ram_limit_mb: parseInt(val('set-ram-limit', s.ram_limit_mb ?? 1024), 10) || 0,
      show_bookmarks_bar: chk('set-bm-bar', s.show_bookmarks_bar),
      restore_tabs_on_startup: chk('set-restore-tabs', s.restore_tabs_on_startup),
      theme_preset: selectedPreset,
      accent_color: val('set-accent', s.accent_color),
      ui_sounds_enabled: chk('set-sounds', s.ui_sounds_enabled),
      vertical_tabs: chk('set-vtabs', s.vertical_tabs),
      tab_hover_previews: chk('set-hover-prev', s.tab_hover_previews),
      hover_converter_enabled: chk('set-converter', s.hover_converter_enabled),
      translate_target_lang: val('set-tr-lang', s.translate_target_lang),
      high_contrast: chk('set-high-contrast', s.high_contrast),
      ui_scale: parseInt(val('set-ui-scale', s.ui_scale || 100), 10) || 100,
      block_popunders: chk('set-popunders', s.block_popunders !== false),
      safeguard_enabled: chk('set-safeguard', s.safeguard_enabled !== false),
      smartscreen_enabled: chk('set-smartscreen', Boolean(s.smartscreen_enabled)),
      youtube_adblock_enabled: chk('set-yt-adblock', s.youtube_adblock_enabled !== false),
      video_pip_enabled: chk('set-video-pip', s.video_pip_enabled !== false),
      password_autofill_enabled: chk('set-pw-autofill', s.password_autofill_enabled !== false),
      show_tab_audio_indicators: chk('set-tab-audio', s.show_tab_audio_indicators !== false),
      compact_tabs: chk('set-compact-tabs', Boolean(s.compact_tabs)),
      smooth_animations: chk('set-smooth-anim', s.smooth_animations !== false),
      show_toolbar_split_btn: chk('set-tb-split', s.show_toolbar_split_btn !== false),
      show_toolbar_cmd_btn: chk('set-tb-cmd', s.show_toolbar_cmd_btn !== false),
      show_toolbar_control_btn: chk('set-tb-control', s.show_toolbar_control_btn !== false),
      show_toolbar_copy_clean_btn: chk('set-tb-clean', s.show_toolbar_copy_clean_btn !== false),
      show_shield_badge_count: chk('set-shield-count', s.show_shield_badge_count !== false),
      cinema_dimmer_enabled: chk('set-cinema-dimmer', Boolean(s.cinema_dimmer_enabled)),
      audio_boost_enabled: chk('set-audio-boost', Boolean(s.audio_boost_enabled)),
      focus_mute_background_enabled: chk('set-focus-mute', Boolean(s.focus_mute_background_enabled)),
      reader_mode_enabled: chk('set-reader-mode', Boolean(s.reader_mode_enabled)),
      json_formatter_enabled: chk('set-json-formatter', Boolean(s.json_formatter_enabled)),
      quick_copy_markdown_enabled: chk('set-copy-md', Boolean(s.quick_copy_markdown_enabled)),
      ...featureCollect(s),
    };
  }

  let saveBusy = false;
  const persistSettings = async (showToastMsg = false) => {
    if (saveBusy) return;
    saveBusy = true;
    try {
      const snap = await invoke('update_settings', { settings: collectSettingsForm() });
      snapshot = snap;
      renderChrome();
      flashSaved();
      if (showToastMsg) showToast(tr('Settings saved'));
    } catch (e) {
      showToast(String(e));
    } finally {
      saveBusy = false;
    }
  };

  // Category sidebar switching & live search across ALL categories
  const searchInp = view.querySelector('#settings-search');
  const searchClear = view.querySelector('#btn-settings-search-clear');
  const searchBanner = view.querySelector('#settings-search-banner');
  const searchCount = view.querySelector('#settings-search-count');
  const noMatchEl = view.querySelector('#settings-no-match');
  const sections = Array.from(view.querySelectorAll('.settings-section'));
  const catBtns = Array.from(view.querySelectorAll('.settings-cat-btn'));

  const updateViewFilter = () => {
    const q = (searchInp.value || '').trim().toLowerCase();
    settingsSearchQuery = searchInp.value || '';
    searchClear.classList.toggle('hidden', !q);
    if (!q) {
      searchBanner.classList.add('hidden');
      noMatchEl.classList.add('hidden');
      sections.forEach(sec => {
        sec.classList.toggle('hidden', sec.dataset.cat !== settingsActiveCat);
        sec.querySelectorAll('.settings-card').forEach(c => c.classList.remove('hidden'));
        sec.querySelectorAll('.settings-item').forEach(r => r.classList.remove('settings-row-hidden'));
      });
      catBtns.forEach(b => b.classList.toggle('active', b.dataset.cat === settingsActiveCat));
      return;
    }
    const tokens = q.split(/\s+/);
    let matchedCards = 0;
    sections.forEach(sec => {
      let secMatches = 0;
      sec.querySelectorAll('.settings-card').forEach(card => {
        const hay = ((card.dataset.keywords || '') + ' ' + (card.dataset.cat || '') + ' ' + (card.innerText || '')).toLowerCase();
        const match = tokens.every(tok => hay.includes(tok));
        card.classList.toggle('hidden', !match);
        if (match) {
          secMatches++;
          matchedCards++;
        }
      });
      sec.classList.toggle('hidden', secMatches === 0);
    });
    catBtns.forEach(b => b.classList.remove('active'));
    noMatchEl.classList.toggle('hidden', matchedCards > 0);
    searchBanner.classList.toggle('hidden', matchedCards === 0);
    if (matchedCards > 0) {
      searchCount.textContent = `${matchedCards} ${tr(matchedCards === 1 ? 'section matched' : 'sections matched')} "${searchInp.value.trim()}"`;
    }
  };

  catBtns.forEach(btn => {
    btn.addEventListener('click', () => {
      settingsActiveCat = btn.dataset.cat;
      if (searchInp.value) searchInp.value = '';
      updateViewFilter();
      const sc = view.querySelector('#settings-content');
      if (sc) sc.scrollTop = 0;
    });
  });

  searchInp.addEventListener('input', updateViewFilter);
  const clearSearch = () => { searchInp.value = ''; updateViewFilter(); searchInp.focus(); };
  searchClear.addEventListener('click', clearSearch);
  view.querySelector('#btn-settings-search-reset').addEventListener('click', clearSearch);
  updateViewFilter();

  // Theme chips & live preview
  view.querySelectorAll('.theme-chip').forEach(btn => {
    btn.addEventListener('click', () => {
      selectedPreset = btn.dataset.preset;
      view.querySelector('#set-accent').value = btn.dataset.accent;
      view.querySelectorAll('.theme-chip').forEach(b => b.classList.toggle('active', b === btn));
      persistSettings(false);
    });
  });

  // Stackable Profile toggle buttons
  view.querySelectorAll('.btn-profile-toggle').forEach(btn => {
    btn.addEventListener('click', async () => {
      const pid = btn.dataset.profile;
      const enable = btn.dataset.next === '1';
      btn.disabled = true;
      try {
        const snap = await invoke('toggle_profile', { profile: pid, enabled: enable });
        snapshot = snap;
        renderChrome();
        hubRenderedKey = '';
        renderFullSettingsPage(view);
        showToast(pid === 'minimal' ? tr('Minimal profile restored') : (enable ? tr('Profile enabled') : tr('Profile turned off')));
      } catch (e) {
        showToast(String(e));
        btn.disabled = false;
      }
    });
  });

  // Custom Profile Builder & JSON Export / Import
  const builderEl = view.querySelector('#custom-profile-builder');
  const loadExtCheckboxes = async (selectedIds = []) => {
    const host = view.querySelector('#cp-ext-list');
    if (!host) return;
    try {
      const info = await invoke('list_extensions');
      const items = (info && info.items) ? info.items : [];
      if (!items.length) {
        host.innerHTML = '<span class="muted" style="font-size:12px;">' + escapeHtml(tr('No extensions installed yet. Click Manage Extensions to add some.')) + '</span>';
        return;
      }
      host.innerHTML = items.map(ext => {
        const key = ext.key || ext.engine_id || '';
        const checked = selectedIds.includes(key) || selectedIds.includes(ext.engine_id || '');
        return '<label class="cp-check-pill"><input type="checkbox" class="cp-ext-cb" value="' + escapeHtml(key) + '" ' + (checked ? 'checked' : '') + ' /><span>🧩 ' + escapeHtml(ext.name || key) + '</span></label>';
      }).join('');
    } catch (_) {
      host.innerHTML = '<span class="muted" style="font-size:12px;">' + escapeHtml(tr('Extensions are available on Windows desktop builds.')) + '</span>';
    }
  };
  const openBuilder = (existing = null) => {
    if (!builderEl) return;
    builderEl.classList.remove('hidden');
    view.querySelector('#cp-builder-title').textContent = existing ? tr('Edit Custom Profile') : tr('Create Custom Profile');
    view.querySelector('#cp-id').value = existing ? (existing.id || '') : '';
    view.querySelector('#cp-name').value = existing ? (existing.name || '') : '';
    view.querySelector('#cp-icon').value = existing ? (existing.icon || '✨') : '✨';
    view.querySelector('#cp-desc').value = existing ? (existing.description || '') : '';
    view.querySelector('#cp-ram').value = existing && existing.ram_limit_mb ? String(existing.ram_limit_mb) : '';
    const fset = new Set(existing ? (existing.features || []) : []);
    view.querySelectorAll('.cp-feat-cb').forEach(cb => { cb.checked = fset.has(cb.value); });
    loadExtCheckboxes(existing ? (existing.extension_ids || []) : []);
    builderEl.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    view.querySelector('#cp-name').focus();
  };
  const closeBuilder = () => { if (builderEl) builderEl.classList.add('hidden'); };

  const btnCreateCp = view.querySelector('#btn-create-custom-profile');
  if (btnCreateCp) btnCreateCp.addEventListener('click', () => openBuilder(null));
  const btnCpCancel = view.querySelector('#btn-cp-cancel');
  if (btnCpCancel) btnCpCancel.addEventListener('click', closeBuilder);
  const btnCpCancelTop = view.querySelector('#btn-cp-cancel-top');
  if (btnCpCancelTop) btnCpCancelTop.addEventListener('click', closeBuilder);
  const btnCpManageExt = view.querySelector('#btn-cp-manage-ext');
  if (btnCpManageExt) btnCpManageExt.addEventListener('click', () => {
    settingsActiveCat = 'network';
    updateViewFilter();
  });
  const btnCpSave = view.querySelector('#btn-cp-save');
  if (btnCpSave) btnCpSave.addEventListener('click', async () => {
    const name = (view.querySelector('#cp-name').value || '').trim();
    if (!name) { showToast(tr('Profile name is required.')); return; }
    const ramRaw = parseInt(view.querySelector('#cp-ram').value || '', 10);
    const profile = {
      id: (view.querySelector('#cp-id').value || '').trim(),
      name,
      icon: (view.querySelector('#cp-icon').value || '✨').trim() || '✨',
      description: (view.querySelector('#cp-desc').value || '').trim(),
      features: Array.from(view.querySelectorAll('.cp-feat-cb:checked')).map(c => c.value),
      ram_limit_mb: ramRaw > 0 ? ramRaw : null,
      extension_ids: Array.from(view.querySelectorAll('.cp-ext-cb:checked')).map(c => c.value),
    };
    try {
      const snap = await invoke('save_custom_profile', { profile });
      snapshot = snap;
      renderChrome();
      hubRenderedKey = '';
      renderFullSettingsPage(view);
      showToast(tr('Custom profile saved'));
    } catch (e) { showToast(String(e)); }
  });

  view.querySelectorAll('.btn-cp-edit').forEach(btn => {
    btn.addEventListener('click', () => {
      const cp = customProfiles.find(c => c.id === btn.dataset.id);
      if (cp) openBuilder(cp);
    });
  });
  view.querySelectorAll('.btn-cp-del').forEach(btn => {
    btn.addEventListener('click', async () => {
      try {
        const snap = await invoke('delete_custom_profile', { id: btn.dataset.id });
        snapshot = snap;
        renderChrome();
        hubRenderedKey = '';
        renderFullSettingsPage(view);
        showToast(tr('Custom profile deleted'));
      } catch (e) { showToast(String(e)); }
    });
  });
  view.querySelectorAll('.btn-cp-export').forEach(btn => {
    btn.addEventListener('click', () => {
      const cp = customProfiles.find(c => c.id === btn.dataset.id);
      if (!cp) return;
      const blob = new Blob([JSON.stringify(cp, null, 2)], { type: 'application/json' });
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = (cp.id || 'moon-profile') + '.json';
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 2000);
      showToast(tr('Profile exported'));
    });
  });
  const btnImpJson = view.querySelector('#btn-import-profile-json');
  if (btnImpJson) btnImpJson.addEventListener('click', () => {
    const inp = document.createElement('input');
    inp.type = 'file';
    inp.accept = '.json,application/json';
    inp.onchange = async () => {
      const file = inp.files && inp.files[0];
      if (!file) return;
      try {
        const parsed = JSON.parse(await file.text());
        const snap = await invoke('save_custom_profile', {
          profile: {
            id: parsed.id || '',
            name: String(parsed.name || 'Imported Profile'),
            icon: String(parsed.icon || '✨'),
            description: String(parsed.description || ''),
            features: Array.isArray(parsed.features) ? parsed.features : [],
            ram_limit_mb: typeof parsed.ram_limit_mb === 'number' ? parsed.ram_limit_mb : null,
            extension_ids: Array.isArray(parsed.extension_ids) ? parsed.extension_ids : [],
          },
        });
        snapshot = snap;
        renderChrome();
        hubRenderedKey = '';
        renderFullSettingsPage(view);
        showToast(tr('Custom profile imported'));
      } catch (e) { showToast(tr('Invalid profile JSON: ') + String(e)); }
    };
    inp.click();
  });

  // Auto-save checkboxes, selects, color, range immediately
  view.querySelectorAll('input[type="checkbox"]:not(.mod-toggle):not(.cp-feat-cb):not(.cp-ext-cb):not(.us-toggle), select:not(#set-ui-lang):not(#set-doh):not(#set-proxy-mode):not(#set-proxy-scheme), input[type="color"]:not(.ct-color)').forEach(el => {
    el.addEventListener('change', () => persistSettings(false));
  });
  view.querySelectorAll('#set-custom-search, #set-homepage, #set-ntp-name, #set-ntp-dim').forEach(el => {
    el.addEventListener('change', () => persistSettings(false));
  });

  // Opt-In Custom DNS & VPN/Proxy dynamic fields + restart banners
  const dohSel = view.querySelector('#set-doh');
  const customDnsWrap = view.querySelector('#custom-dns-url-wrap');
  const customDnsInp = view.querySelector('#set-custom-dns-url');
  const dnsRestartBanner = view.querySelector('#dns-restart-banner');
  const proxyModeSel = view.querySelector('#set-proxy-mode');
  const proxyConfigWrap = view.querySelector('#proxy-config-wrap');
  const proxySchemeWrap = view.querySelector('#proxy-scheme-wrap');
  const proxySchemeSel = view.querySelector('#set-proxy-scheme');
  const proxyHostInp = view.querySelector('#set-proxy-host');
  const proxyPortInp = view.querySelector('#set-proxy-port');
  const proxyBypassInp = view.querySelector('#set-proxy-bypass');
  const vpnRestartBanner = view.querySelector('#vpn-restart-banner');

  const updateNetRestartBanners = () => {
    if (!startupNetState) return;
    const curDoh = dohSel ? dohSel.value : 'off';
    const curDnsUrl = customDnsInp ? customDnsInp.value.trim() : '';
    const dnsChanged = curDoh !== startupNetState.doh_provider || (curDoh === 'custom' && curDnsUrl !== startupNetState.custom_dns_url);
    if (dnsRestartBanner) dnsRestartBanner.classList.toggle('hidden', !dnsChanged);

    const curPm = proxyModeSel ? proxyModeSel.value : 'off';
    const curPs = proxySchemeSel ? proxySchemeSel.value : 'socks5';
    const curPh = proxyHostInp ? proxyHostInp.value.trim() : '';
    const curPp = proxyPortInp ? (parseInt(proxyPortInp.value, 10) || 0) : 0;
    const curPb = proxyBypassInp ? proxyBypassInp.value.trim() : '';
    const vpnChanged = curPm !== startupNetState.proxy_mode
      || (curPm !== 'off' && (curPs !== startupNetState.proxy_scheme || curPh !== startupNetState.proxy_host || curPp !== startupNetState.proxy_port || curPb !== startupNetState.proxy_bypass_list));
    if (vpnRestartBanner) vpnRestartBanner.classList.toggle('hidden', !vpnChanged);
  };
  updateNetRestartBanners();

  if (dohSel) {
    dohSel.addEventListener('change', () => {
      const isCustom = dohSel.value === 'custom';
      if (customDnsWrap) customDnsWrap.classList.toggle('hidden', !isCustom);
      updateNetRestartBanners();
      if (!isCustom || (customDnsInp && customDnsInp.value.trim())) {
        persistSettings(false);
      }
    });
  }
  if (customDnsInp) {
    customDnsInp.addEventListener('change', () => {
      updateNetRestartBanners();
      persistSettings(false);
    });
  }
  if (proxyModeSel) {
    proxyModeSel.addEventListener('change', () => {
      const mode = proxyModeSel.value;
      if (proxyConfigWrap) proxyConfigWrap.classList.toggle('hidden', mode === 'off');
      if (proxySchemeWrap) proxySchemeWrap.classList.toggle('hidden', mode === 'local_socks');
      if (mode === 'local_socks') {
        if (proxyHostInp && !proxyHostInp.value.trim()) proxyHostInp.value = '127.0.0.1';
        if (proxyPortInp && !(parseInt(proxyPortInp.value, 10) > 0)) proxyPortInp.value = '9050';
      }
      updateNetRestartBanners();
      if (mode === 'off' || (proxyHostInp && proxyHostInp.value.trim() && proxyPortInp && parseInt(proxyPortInp.value, 10) > 0)) {
        persistSettings(false);
      }
    });
  }
  [proxySchemeSel, proxyHostInp, proxyPortInp, proxyBypassInp].forEach(el => {
    if (!el) return;
    el.addEventListener('change', () => {
      updateNetRestartBanners();
      if (!proxyModeSel || proxyModeSel.value === 'off' || (proxyHostInp && proxyHostInp.value.trim() && proxyPortInp && parseInt(proxyPortInp.value, 10) > 0)) {
        persistSettings(false);
      }
    });
  });
  const doSaveAndRestart = async () => {
    try {
      await invoke('update_settings', { settings: collectSettingsForm() });
      await invoke('relaunch_app');
    } catch (e) { showToast(String(e)); }
  };
  const dnsRestartBtn = view.querySelector('#btn-dns-restart-now');
  if (dnsRestartBtn) dnsRestartBtn.addEventListener('click', doSaveAndRestart);
  const vpnRestartBtn = view.querySelector('#btn-vpn-restart-now');
  if (vpnRestartBtn) vpnRestartBtn.addEventListener('click', doSaveAndRestart);
  const leakBtn = view.querySelector('#btn-check-ip-dns-leaks');
  if (leakBtn) leakBtn.addEventListener('click', () => {
    invoke('new_tab', { url: 'https://ipleak.net/', incognito: false }).then(applySnapshot).catch(e => showToast(String(e)));
  });

  bindFeatureSettings(view, s, collectSettingsForm);

  view.querySelectorAll('.btn-rm-container').forEach(btn => {
    btn.addEventListener('click', async () => {
      try {
        const snap = await invoke('remove_container', { containerId: btn.dataset.cid });
        applySnapshot(snap);
        renderSettingsPage();
        showToast(tr('Container removed'));
      } catch (e) { showToast(String(e)); }
    });
  });
  const addCtBtn = view.querySelector('#btn-add-container');
  if (addCtBtn) {
    addCtBtn.addEventListener('click', async () => {
      const nameInp = view.querySelector('#inp-new-container-name');
      const colorInp = view.querySelector('#inp-new-container-color');
      const name = (nameInp?.value || '').trim();
      if (!name) { showToast(tr('Enter a container name')); return; }
      try {
        const snap = await invoke('add_container', { name, color: colorInp?.value || '#06b6d4', icon: '📦' });
        applySnapshot(snap);
        renderSettingsPage();
        showToast(tr('Container added'));
      } catch (e) { showToast(String(e)); }
    });
  }

  const usListEl = view.querySelector('#set-userscripts-list');
  async function refreshUserscriptsList() {
    if (!usListEl) return;
    try {
      const list = await invoke('list_userscripts');
      if (!list || list.length === 0) {
        usListEl.innerHTML = '<span class="muted" style="font-size:12px;">' + escapeHtml(tr('No userscripts installed yet.')) + '</span>';
        return;
      }
      usListEl.innerHTML = list.map(u =>
        '<div class="userscript-item">' +
        '<div style="min-width:0;flex:1;">' +
        '<div style="font-size:12.5px;font-weight:600;">' + escapeHtml(u.name) + ' <span class="muted" style="font-weight:400;font-size:11px;">v' + escapeHtml(u.version || '1.0') + ' · ' + escapeHtml(u.run_at || 'document-end') + '</span></div>' +
        (u.description ? '<div class="muted" style="font-size:11.5px;margin-top:2px;">' + escapeHtml(u.description) + '</div>' : '') +
        '<div>' + (u.matches || []).slice(0, 4).map(m => '<span class="userscript-match-badge">' + escapeHtml(m) + '</span>').join('') + '</div>' +
        '</div>' +
        '<div style="display:flex;align-items:center;gap:8px;flex-shrink:0;">' +
        '<label class="switch" style="margin:0;"><input type="checkbox" class="us-toggle" data-usid="' + escapeHtml(u.id) + '" ' + (u.enabled ? 'checked' : '') + ' /><span class="slider"></span></label>' +
        '<button class="btn-ghost btn-sm btn-us-del" data-usid="' + escapeHtml(u.id) + '">' + escapeHtml(tr('Delete')) + '</button>' +
        '</div></div>'
      ).join('');
      usListEl.querySelectorAll('.us-toggle').forEach(cb => {
        cb.addEventListener('change', async () => {
          await invoke('toggle_userscript', { id: cb.dataset.usid, enabled: cb.checked });
          showToast(cb.checked ? tr('Userscript enabled') : tr('Userscript disabled'));
        });
      });
      usListEl.querySelectorAll('.btn-us-del').forEach(btn => {
        btn.addEventListener('click', async () => {
          await invoke('delete_userscript', { id: btn.dataset.usid });
          refreshUserscriptsList();
          showToast(tr('Userscript deleted'));
        });
      });
    } catch (e) {
      usListEl.innerHTML = '<span class="muted" style="font-size:12px;">' + escapeHtml(String(e)) + '</span>';
    }
  }
  refreshUserscriptsList();

  const usImportBtn = view.querySelector('#btn-us-import');
  if (usImportBtn) {
    usImportBtn.addEventListener('click', async () => {
      try {
        const picked = await invoke('plugin:dialog|open', {
          multiple: false,
          filters: [{ name: 'Userscript (.user.js)', extensions: ['js'] }],
        });
        const path = Array.isArray(picked) ? picked[0] : picked;
        if (!path) return;
        await invoke('import_userscript_file', { path });
        refreshUserscriptsList();
        showToast(tr('Userscript imported'));
      } catch (e) { showToast(String(e)); }
    });
  }
  const usToggleEd = view.querySelector('#btn-us-toggle-editor');
  const usEdBox = view.querySelector('#us-editor-box');
  if (usToggleEd && usEdBox) usToggleEd.addEventListener('click', () => usEdBox.classList.toggle('hidden'));
  const usCancel = view.querySelector('#btn-us-cancel');
  if (usCancel && usEdBox) usCancel.addEventListener('click', () => usEdBox.classList.add('hidden'));
  const usSave = view.querySelector('#btn-us-save');
  if (usSave) {
    usSave.addEventListener('click', async () => {
      const ta = view.querySelector('#us-source-input');
      const src = (ta?.value || '').trim();
      if (!src) { showToast(tr('Paste userscript code first')); return; }
      try {
        await invoke('save_userscript_source', { source: src, filename: null });
        if (ta) ta.value = '';
        if (usEdBox) usEdBox.classList.add('hidden');
        refreshUserscriptsList();
        showToast(tr('Userscript saved'));
      } catch (e) { showToast(String(e)); }
    });
  }

  view.querySelector('#btn-save-settings').addEventListener('click', () => persistSettings(true));
  view.querySelector('#btn-save-relaunch').addEventListener('click', async () => {
    await invoke('update_settings', { settings: collectSettingsForm() });
    await invoke('relaunch_app');
  });
  view.querySelector('#btn-open-ghost-settings').addEventListener('click', () => {
    invoke('open_ghost_window').catch(e => showToast('Ghost Window error: ' + e));
  });
  const syncSetBtn = view.querySelector('#btn-open-sync-settings');
  if (syncSetBtn) syncSetBtn.addEventListener('click', () => togglePanel('sync'));

  const setDefBtn = view.querySelector('#btn-set-default-settings');
  if (setDefBtn && !snapshot.is_default_browser) {
    setDefBtn.addEventListener('click', async () => {
      try {
        await invoke('open_default_browser_settings');
        showToast(tr('Select MoonBrowser in Windows Default Apps'));
      } catch (err) {
        showToast(String(err));
      }
    });
  }
  const impWizBtn = view.querySelector('#btn-open-import-wizard');
  if (impWizBtn) impWizBtn.addEventListener('click', () => openOnboardingWizard(1));
  const tourWizBtn = view.querySelector('#btn-open-welcome-wizard');
  if (tourWizBtn) tourWizBtn.addEventListener('click', () => openOnboardingWizard(0));

  const checkUpdBtn = view.querySelector('#btn-check-updates');
  if (checkUpdBtn) {
    checkUpdBtn.addEventListener('click', async () => {
      const box = view.querySelector('#upd-status-box');
      if (aboutUpdateBusy) return;
      checkUpdBtn.disabled = true;
      checkUpdBtn.textContent = tr('Checking...');
      if (box) box.textContent = tr('Checking for updates...');
      aboutUpdateError = '';
      try {
        const res = await invoke('check_for_updates', { manual: true });
        lastUpdateCheck = res;
        if (box) box.textContent = res.message || '';
      } catch (err) {
        lastUpdateCheck = { status: 'error', message: String(err) };
        if (box) box.textContent = String(err);
      } finally {
        checkUpdBtn.disabled = false;
        checkUpdBtn.textContent = tr('Check for Updates');
        renderAboutUpdate(view);
      }
    });
  }
  const restartBtn = view.querySelector('#btn-upd-restart');
  if (restartBtn) restartBtn.addEventListener('click', () => startAboutUpdate(view));
  const retryBtn = view.querySelector('#btn-upd-retry');
  if (retryBtn) retryBtn.addEventListener('click', () => startAboutUpdate(view));
  const notesBtn = view.querySelector('#btn-upd-release-notes');
  if (notesBtn) notesBtn.addEventListener('click', () => invoke('open_release_page').catch(() => {}));
  renderAboutUpdate(view);

  const updBtn = view.querySelector('#btn-upd-lists');
  if (updBtn) {
    updBtn.addEventListener('click', async () => {
      updBtn.disabled = true;
      updBtn.textContent = 'Updating...';
      try {
        const m = await invoke('update_filter_lists');
        showToast(`Updated ${m.total_rules.toLocaleString()} filter rules`);
        await refreshSnapshot();
        hubRenderedKey = '';
        renderFullSettingsPage(view);
      } catch (err) {
        showToast('Filter update failed: ' + err);
      } finally {
        updBtn.disabled = false;
        updBtn.textContent = tr('Update Filter Lists Now');
      }
    });
  }

  const addCustomBtn = view.querySelector('#btn-add-custom-list');
  const customUrlInp = view.querySelector('#inp-custom-filter-url');
  if (addCustomBtn && customUrlInp) {
    const doAdd = async () => {
      const url = (customUrlInp.value || '').trim();
      if (!url) return;
      addCustomBtn.disabled = true;
      addCustomBtn.textContent = tr('Adding...');
      try {
        const next = await invoke('add_custom_filter_list', { url });
        customUrlInp.value = '';
        applySnapshot(next);
        hubRenderedKey = '';
        renderFullSettingsPage(view);
        showToast(tr('Custom filter list added'));
      } catch (err) {
        showToast(String(err));
      } finally {
        addCustomBtn.disabled = false;
        addCustomBtn.textContent = tr('Add List');
      }
    };
    addCustomBtn.addEventListener('click', doAdd);
    customUrlInp.addEventListener('keydown', (e) => { if (e.key === 'Enter') doAdd(); });
  }
  view.querySelectorAll('.btn-rm-custom-list').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const url = btn.getAttribute('data-url') || '';
      const next = await invoke('remove_custom_filter_list', { url });
      applySnapshot(next);
      hubRenderedKey = '';
      renderFullSettingsPage(view);
      showToast(tr('Custom filter list removed'));
    });
  });
  const refreshCustomBtn = view.querySelector('#btn-refresh-custom-lists');
  if (refreshCustomBtn) {
    refreshCustomBtn.addEventListener('click', async () => {
      refreshCustomBtn.disabled = true;
      refreshCustomBtn.textContent = tr('Refreshing...');
      try {
        const next = await invoke('refresh_custom_filter_lists');
        applySnapshot(next);
        hubRenderedKey = '';
        renderFullSettingsPage(view);
        showToast(tr('Custom filter lists refreshed'));
      } catch (err) {
        showToast(String(err));
      } finally {
        refreshCustomBtn.disabled = false;
        refreshCustomBtn.textContent = tr('Refresh Lists');
      }
    });
  }
}

function renderSettingsPanel(titleEl, body) {
  openSettingsPage();
  return;
}


// --- Settings -> About: one-click "Update & Restart" (silent, verified, no installer wizard) ---

let aboutUpdateBusy = false;
let aboutUpdateError = '';
let aboutUpdateStage = '';
let aboutUpdateView = null;

function aboutUpdateAvailable() {
  return Boolean(lastUpdateCheck && lastUpdateCheck.status === 'update_available' && lastUpdateCheck.latest_version);
}

function aboutStageLabel(stage, ver, pct) {
  if (stage === 'verifying') return tr('Verifying Ed25519 signature & SHA-256…');
  if (stage === 'installing') return tr('Installing update & restarting…');
  const base = tr('Downloading v{v}…').replace('{v}', ver || '');
  return pct > 0 ? base + ' ' + pct + '%' : base;
}

function renderAboutUpdate(view) {
  if (!view) return;
  aboutUpdateView = view;
  const actions = view.querySelector('#upd-inline-actions');
  if (!actions) return;
  const progress = view.querySelector('#upd-inline-progress');
  const errBox = view.querySelector('#upd-inline-error');
  const avail = aboutUpdateAvailable();
  const ver = avail ? String(lastUpdateCheck.latest_version) : '';
  actions.classList.toggle('hidden', !avail || aboutUpdateBusy);
  const btn = view.querySelector('#btn-upd-restart');
  if (btn) {
    btn.textContent = tr('Update & Restart (v{v})').replace('{v}', ver);
    btn.disabled = aboutUpdateBusy || !(lastUpdateCheck && lastUpdateCheck.asset_url);
  }
  progress.classList.toggle('hidden', !aboutUpdateBusy);
  if (aboutUpdateBusy) view.querySelector('#upd-inline-stage').textContent = aboutStageLabel(aboutUpdateStage, ver, 0);
  const showErr = Boolean(aboutUpdateError) && !aboutUpdateBusy;
  errBox.classList.toggle('hidden', !showErr);
  if (showErr) view.querySelector('#upd-inline-error-text').textContent = aboutUpdateError;
  const retry = view.querySelector('#btn-upd-retry');
  if (retry) retry.classList.toggle('hidden', !avail);
}

async function startAboutUpdate(view) {
  if (aboutUpdateBusy || !aboutUpdateAvailable()) return;
  aboutUpdateBusy = true;
  aboutUpdateError = '';
  aboutUpdateStage = 'downloading';
  renderAboutUpdate(view);
  const checkBtn = view.querySelector('#btn-check-updates');
  if (checkBtn) checkBtn.disabled = true;
  try {
    const res = await invoke('install_update', { version: String(lastUpdateCheck.latest_version) });
    if (typeof res === 'string' && res.startsWith('Verified .deb')) {
      aboutUpdateBusy = false;
      aboutUpdateStage = '';
      renderAboutUpdate(view);
      const statusEl = view.querySelector('#about-update-status');
      if (statusEl) statusEl.textContent = res;
      if (checkBtn) checkBtn.disabled = false;
      showToast(res);
    } else {
      aboutUpdateStage = 'installing';
      renderAboutUpdate(view);
    }
  } catch (err) {
    aboutUpdateBusy = false;
    const msg = String(err);
    aboutUpdateError = msg === 'cancelled' ? tr('Download cancelled.') : msg;
    if (checkBtn) checkBtn.disabled = false;
    renderAboutUpdate(view);
  }
}

// --- Auto-update (kept for the launch prompt; never in Ghost Window) ---

async function runUpdateCheck(manual) {
  if (snapshot && snapshot.is_ghost_window) return;
  let res;
  try {
    res = await invoke('check_for_updates', { manual });
  } catch (_) {
    res = { status: 'error', message: "Couldn't check for updates right now." };
  }
  lastUpdateCheck = res;
  if (res.status === 'update_available') {
    showUpdateModal(res);
  } else if (manual) {
    showToast(res.status === 'up_to_date' ? "You're up to date." : res.message);
  }
}

function updEl(id) { return document.getElementById(id); }

function showUpdateModal(info) {
  pendingUpdatePrompt = info;
  updateDownloading = false;
  // Release notes are untrusted: plain text only (textContent, never innerHTML)
  updEl('upd-cur').textContent = 'Current v' + (info.current_version || '');
  updEl('upd-new').textContent = 'v' + (info.latest_version || '');
  updEl('upd-notes').textContent = info.notes || '';
  updEl('upd-error').classList.add('hidden');
  updEl('upd-progress').classList.add('hidden');
  for (const id of ['btn-upd-now', 'btn-upd-skip', 'btn-upd-later']) updEl(id).classList.remove('hidden');
  updEl('btn-upd-cancel').classList.add('hidden');
  updEl('btn-upd-page').classList.toggle('hidden', Boolean(info.asset_url));
  updEl('btn-upd-now').disabled = !info.asset_url;
  if (!info.asset_url) showUpdateError('The installer for this platform is missing from the release. You can download it from the release page.');
  updEl('update-overlay').classList.remove('hidden');
  syncLayoutInsets(true);
  updEl('btn-upd-now').focus();
}

function showUpdateError(msg) {
  const e = updEl('upd-error');
  e.textContent = msg;
  e.classList.remove('hidden');
}

/// "Ask again next time" (also Esc / X): dismiss for this session only.
function closeUpdateModal() {
  if (updateDownloading) return;
  pendingUpdatePrompt = null;
  updEl('update-overlay').classList.add('hidden');
  syncLayoutInsets(true);
}

function formatMB(n) { return (n / (1024 * 1024)).toFixed(1) + ' MB'; }

function bindUpdateModal() {
  updEl('btn-upd-later').addEventListener('click', closeUpdateModal);
  updEl('btn-upd-x').addEventListener('click', closeUpdateModal);
  updEl('btn-upd-skip').addEventListener('click', async () => {
    const info = pendingUpdatePrompt;
    if (info && info.latest_version) {
      try { await invoke('skip_update_version', { version: info.latest_version }); } catch (_) {}
      showToast('Skipped v' + info.latest_version + '. You will be told about newer versions.');
    }
    closeUpdateModal();
  });
  updEl('btn-upd-page').addEventListener('click', () => invoke('open_release_page'));
  updEl('btn-upd-cancel').addEventListener('click', () => invoke('cancel_update_download'));
  updEl('btn-upd-now').addEventListener('click', async () => {
    updateDownloading = true;
    updEl('upd-error').classList.add('hidden');
    for (const id of ['btn-upd-now', 'btn-upd-skip', 'btn-upd-later', 'btn-upd-page']) updEl(id).classList.add('hidden');
    updEl('btn-upd-cancel').classList.remove('hidden');
    updEl('upd-progress').classList.remove('hidden');
    updEl('upd-progress-text').textContent = 'Starting download...';
    try {
      await invoke('install_update');
      updEl('upd-progress-text').textContent = 'Verified. Starting installer...';
    } catch (err) {
      updateDownloading = false;
      const msg = String(err);
      updEl('btn-upd-cancel').classList.add('hidden');
      updEl('upd-progress').classList.add('hidden');
      for (const id of ['btn-upd-now', 'btn-upd-later', 'btn-upd-page']) updEl(id).classList.remove('hidden');
      if (msg === 'cancelled') showUpdateError('Download cancelled.');
      else if (msg === 'missing_asset') showUpdateError('The installer for this platform is missing from the release.');
      else if (msg === 'deb_fallback') showUpdateError('Verified package opened in your software installer (automatic install was not available).');
      else showUpdateError(msg);
    }
  });
}

// --- Command Palette & Tab Search (Ctrl+K / Ctrl+Shift+A) ---

const PALETTE_COMMANDS = [
  { id: 'new_tab', title: 'New Tab', sub: 'Ctrl+T', run: () => openNewTab(false) },
  { id: 'new_incognito', title: 'New Private Tab', sub: 'Ctrl+Shift+N', run: () => openNewTab(true) },
  { id: 'new_ghost', title: 'New Ghost Window (Tor)', sub: 'Ctrl+Shift+G · IP Masked via Tor', run: () => invoke('open_ghost_window').catch(e => showToast('Ghost Window error: ' + e)) },
  { id: 'reopen_closed', title: 'Reopen Closed Tab', sub: 'Ctrl+Shift+T', run: () => invoke('reopen_closed_tab').then(applySnapshot) },
  { id: 'duplicate_tab', title: 'Duplicate Tab', sub: 'Ctrl+Shift+D', run: () => { const t = activeTab(); if (t) invoke('duplicate_tab', { tabId: t.id }).then(applySnapshot); } },
  { id: 'split_screen', title: 'Toggle Split Screen (Two Tabs Side by Side)', sub: 'Layout', run: () => invoke('toggle_split_screen', { tabId: null }).then(applySnapshot) },
  { id: 'vertical_tabs', title: 'Toggle Vertical Tabs', sub: 'Layout', run: () => toggleVerticalTabs() },
  { id: 'shields', title: 'Open Moon Shield Panel', sub: 'Privacy', run: () => togglePanel('shields') },
  { id: 'force_dark', title: 'Toggle Force Dark Mode for Current Site', sub: 'Display', run: () => invoke('toggle_site_force_dark').then(applySnapshot) },
  { id: 'moon_control', title: 'Open Moon Control (Live RAM / CPU & Tab Reaper)', sub: 'Performance', run: () => togglePanel('control') },
  { id: 'reader_mode', title: 'Toggle Reader Mode', sub: 'Reading', run: () => invoke('toggle_reader_mode') },
  { id: 'profiles', title: 'Open Profiles', sub: 'Settings', run: () => openSettingsPage('profiles') },
  { id: 'profiles_minimal', title: 'Reset Profiles to Minimal', sub: 'Settings', run: () => invoke('toggle_profile', { profile: 'minimal', enabled: true }).then(applySnapshot).then(() => showToast(tr('Profiles reset to Minimal'))) },
  { id: 'pip', title: 'Video Pop-out (Picture-in-Picture)', sub: 'Media', run: () => invoke('trigger_pip') },
  { id: 'shot_visible', title: 'Screenshot — Visible Area (PNG)', sub: 'Capture', run: () => takeScreenshot(false) },
  { id: 'shot_full', title: 'Screenshot — Full Page (PNG)', sub: 'Capture', run: () => takeScreenshot(true) },
  { id: 'translate', title: 'Translate Page via Google Translate', sub: 'On Request', run: () => translateActivePage() },
  { id: 'qr_code', title: 'Show QR Code for Current Page', sub: 'Share', run: () => togglePanel('qr') },
  { id: 'local_sync', title: 'Local Wi-Fi Sync (PC ↔ Phone via QR)', sub: 'E2E Encrypted · Zero Cloud', run: () => togglePanel('sync') },
  { id: 'print_pdf', title: 'Print Page', sub: 'Ctrl+P', run: () => invoke('print_page') },
  { id: 'save_pdf', title: 'Save Page as PDF...', sub: 'Export', run: () => savePageAsPdf() },
  { id: 'copy_clean', title: 'Copy Clean URL (Strip Tracking Params)', sub: 'Ctrl+Shift+C', run: () => copyCleanActiveUrl() },
  { id: 'cinema_dimmer', title: 'Toggle Cinema Lights-Off Dimmer', sub: 'Alt+L · Movie Geek', run: () => invoke('toggle_cinema_dimmer') },
  { id: 'copy_markdown', title: 'Copy Page as Markdown', sub: 'AI / Dev', run: () => invoke('copy_page_as_markdown') },
  { id: 'mute_tab', title: 'Mute / Unmute Current Tab', sub: 'Ctrl+M', run: () => invoke('toggle_mute_tab', { tabId: null }).then(applySnapshot) },
  { id: 'find_in_page', title: 'Find in Page', sub: 'Ctrl+F', run: () => openFindBar() },
  { id: 'sleep_tabs', title: 'Sleep All Inactive Tabs', sub: 'Low RAM', run: async () => { const c = await invoke('sleep_inactive_tabs_now'); showToast(`Slept ${c} inactive tab(s)`); refreshSnapshot(); } },
  { id: 'bookmarks', title: 'Open Bookmarks', sub: 'Panel', run: () => togglePanel('bookmarks') },
  { id: 'bookmark_manager', title: 'Open Full Bookmark Manager', sub: 'Ctrl+Shift+O', run: () => openInternalPage('moon://bookmarks') },
  { id: 'history', title: 'Open History', sub: 'Ctrl+H', run: () => togglePanel('history') },
  { id: 'closed_tabs', title: 'Recently Closed Tabs', sub: 'History', run: () => togglePanel('history') },
  { id: 'find_next', title: 'Find Next', sub: 'F3 / Ctrl+G', run: () => { if (!findBarOpen) openFindBar(); invoke('find_in_page', { query: document.getElementById('find-input')?.value || '', forward: true }); } },
  { id: 'downloads', title: 'Open Downloads', sub: 'Ctrl+J', run: () => togglePanel('downloads') },
  { id: 'vault', title: 'Open Password Vault', sub: 'Security', run: () => togglePanel('vault') },
  { id: 'settings', title: 'Open Settings', sub: 'Preferences', run: () => togglePanel('settings') },
];

async function openCommandPalette(tabOnly = false) {
  paletteOpen = true;
  paletteTabOnly = tabOnly;
  paletteSelectedIdx = 0;
  if (!tabOnly && cachedHistory.length === 0) {
    try { cachedHistory = await invoke('get_history'); } catch (_) {}
  }
  const ov = document.getElementById('cmd-palette-overlay');
  const inp = document.getElementById('palette-input');
  ov.classList.remove('hidden');
  inp.placeholder = tabOnly
    ? 'Search open tabs...'
    : 'Search tabs, bookmarks, history, commands, or enter URL...';
  inp.value = '';
  renderPaletteResults('');
  syncLayoutInsets(true);
  inp.focus();
}

async function ensureOmniboxHistory() {
  if (cachedHistory.length || (snapshot && snapshot.is_ghost_window)) return;
  try { cachedHistory = await invoke('get_history'); } catch (_) { cachedHistory = []; }
}

function hideOmniboxSuggest() {
  if (!omniboxSuggestOpen && omniboxSuggestItems.length === 0) return;
  omniboxSuggestOpen = false;
  omniboxSuggestItems = [];
  omniboxSuggestIdx = -1;
  const box = document.getElementById('omnibox-suggest');
  if (box) {
    box.classList.add('hidden');
    box.innerHTML = '';
  }
  syncLayoutInsets(true);
}

function moveOmniboxSuggest(delta) {
  if (!omniboxSuggestItems.length) return;
  omniboxSuggestIdx = (omniboxSuggestIdx + delta + omniboxSuggestItems.length) % omniboxSuggestItems.length;
  const rows = document.querySelectorAll('#omnibox-suggest .omnibox-hit');
  rows.forEach((row, idx) => row.classList.toggle('selected', idx === omniboxSuggestIdx));
  rows[omniboxSuggestIdx]?.scrollIntoView({ block: 'nearest' });
  const hit = omniboxSuggestItems[omniboxSuggestIdx];
  const omnibox = document.getElementById('omnibox');
  if (hit && omnibox) omnibox.value = hit.url;
}

function scheduleOmniboxSuggest() {
  clearTimeout(omniboxSuggestTimer);
  omniboxSuggestTimer = setTimeout(() => { renderOmniboxSuggest(); }, 60);
}

async function renderOmniboxSuggest() {
  const omnibox = document.getElementById('omnibox');
  const box = document.getElementById('omnibox-suggest');
  if (!omnibox || !box || typeof moonRankOmnibox !== 'function') return;
  const query = omnibox.value.trim();
  const current = activeTab();
  if (!query || (current && query === current.url)) {
    hideOmniboxSuggest();
    return;
  }
  await ensureOmniboxHistory();
  const hits = moonRankOmnibox(query, {
    tabs: snapshot ? snapshot.tabs : [],
    bookmarks: snapshot ? snapshot.bookmarks : [],
    history: cachedHistory,
    includeHistory: !(snapshot && snapshot.is_ghost_window),
    limit: 8,
  });
  omniboxSuggestItems = hits;
  omniboxSuggestIdx = -1;
  box.innerHTML = '';
  if (!hits.length) {
    hideOmniboxSuggest();
    return;
  }
  for (const hit of hits) {
    const row = document.createElement('div');
    row.className = 'omnibox-hit';
    row.setAttribute('role', 'option');
    row.innerHTML = `
      <div class="omnibox-hit-main">
        <div class="omnibox-hit-title">${escapeHtml(hit.title)}</div>
        <div class="omnibox-hit-url">${escapeHtml(hit.url)}</div>
      </div>
      <span class="omnibox-hit-kind">${escapeHtml(tr(hit.kind === 'tab' ? 'Tab' : hit.kind === 'bookmark' ? 'Bookmark' : 'History'))}</span>
    `;
    row.addEventListener('mousedown', (e) => {
      e.preventDefault();
      const mode = moonOpenMode(e, moonMiddleOpensBackground());
      hideOmniboxSuggest();
      if (mode === 'here' && hit.kind === 'tab' && hit.tabId) invoke('switch_tab', { tabId: hit.tabId }).then(applySnapshot);
      else moonOpenLibraryUrl(hit.url, mode);
    });
    row.addEventListener('auxclick', (e) => {
      if (e.button !== 1) return;
      e.preventDefault();
      hideOmniboxSuggest();
      moonOpenLibraryUrl(hit.url, moonOpenMode(e, moonMiddleOpensBackground()));
    });
    box.appendChild(row);
  }
  omniboxSuggestOpen = true;
  box.classList.remove('hidden');
  syncLayoutInsets(true);
}

function closeCommandPalette() {
  if (!paletteOpen) return;
  paletteOpen = false;
  document.getElementById('cmd-palette-overlay').classList.add('hidden');
  document.getElementById('palette-results').innerHTML = '';
  paletteItems = [];
  if (openPanel !== 'history') cachedHistory = [];
  syncLayoutInsets(true);
}

function movePaletteSelection(delta) {
  if (paletteItems.length === 0) return;
  paletteSelectedIdx = (paletteSelectedIdx + delta + paletteItems.length) % paletteItems.length;
  const rows = document.querySelectorAll('#palette-results .pal-row');
  rows.forEach((row, idx) => row.classList.toggle('selected', idx === paletteSelectedIdx));
  rows[paletteSelectedIdx]?.scrollIntoView({ block: 'nearest' });
}

function renderPaletteResults(query) {
  const q = (query || '').trim().toLowerCase();
  const items = [];

  if (snapshot) {
    const tabs = q && typeof moonRankOmnibox === 'function'
      ? moonRankOmnibox(query, { tabs: snapshot.tabs, bookmarks: [], history: [], includeHistory: false, limit: 6 })
          .map(hit => snapshot.tabs.find(t => t.id === hit.tabId))
          .filter(Boolean)
      : snapshot.tabs;
    for (const t of tabs) {
      if (!q || (t.title || '').toLowerCase().includes(q) || (t.url || '').toLowerCase().includes(q)) {
        items.push({
          tag: t.sleeping ? 'Tab 🌙' : 'Tab',
          title: t.title || t.url || 'New Tab',
          sub: t.url,
          run: () => invoke('switch_tab', { tabId: t.id }).then(applySnapshot),
        });
      }
    }
  }

  if (!paletteTabOnly) {
    for (const c of PALETTE_COMMANDS) {
      const title = tr(c.title);
      if (!q || title.toLowerCase().includes(q) || c.title.toLowerCase().includes(q) || c.sub.toLowerCase().includes(q)) {
        items.push({ tag: 'Command', title, sub: c.sub, run: c.run });
      }
    }
    if (snapshot && !snapshot.is_ghost_window) {
      for (const ws of (snapshot.workspaces || [])) {
        const title = tr('Switch Workspace') + ': ' + ws.name;
        if (!q || title.toLowerCase().includes(q) || 'workspace'.includes(q)) {
          items.push({
            tag: 'Workspace',
            title,
            sub: ws.id === (snapshot.active_workspace_id || 'general') ? tr('Active') : tr('Auto-sleeps inactive tabs'),
            run: () => invoke('switch_workspace', { workspaceId: ws.id }).then(applySnapshot),
          });
        }
      }
      const createWsTitle = tr('Create New Workspace');
      if (!q || createWsTitle.toLowerCase().includes(q) || 'workspace'.includes(q)) {
        items.push({
          tag: 'Workspace',
          title: createWsTitle,
          sub: tr('Organize tabs and save RAM'),
          run: () => {
            const name = window.prompt(tr('Workspace name:'), 'Work');
            if (name && name.trim()) invoke('create_workspace', { name: name.trim(), color: '#a855f7', icon: '📂' }).then(applySnapshot);
          },
        });
      }
      for (const ct of (snapshot.containers || [])) {
        const title = tr('New Container Tab') + ': ' + ct.name;
        if (!q || title.toLowerCase().includes(q) || 'container'.includes(q)) {
          items.push({
            tag: 'Container',
            title,
            sub: tr('Isolated cookies & storage'),
            run: () => invoke('create_tab', { url: null, incognito: false, containerId: ct.id }).then(applySnapshot),
          });
        }
      }
    }
    if (q && snapshot && typeof moonRankOmnibox === 'function') {
      const ranked = moonRankOmnibox(query, {
        tabs: [],
        bookmarks: snapshot.bookmarks || [],
        history: cachedHistory,
        includeHistory: !snapshot.is_ghost_window,
        limit: 8,
      });
      for (const hit of ranked) {
        items.push({
          tag: hit.kind === 'bookmark' ? 'Bookmark' : 'History',
          title: hit.title,
          sub: hit.url,
          run: () => invoke('navigate', { input: hit.url }).then(applySnapshot),
        });
      }
    } else if (snapshot) {
      for (const b of snapshot.bookmarks || []) {
        if (!q || String(b.title || '').toLowerCase().includes(q) || String(b.url || '').toLowerCase().includes(q)) {
          items.push({
            tag: 'Bookmark',
            title: b.title || b.url,
            sub: b.url,
            run: () => invoke('navigate', { input: b.url }).then(applySnapshot),
          });
        }
      }
    }
  }

  const searchItem = (q && !paletteTabOnly) ? {
    tag: 'Web',
    title: `${tr('Open or Search')} "${query.trim()}"`,
    sub: tr('Navigate in active tab'),
    run: () => invoke('navigate', { input: query.trim() }).then(applySnapshot),
  } : null;
  paletteItems = items.slice(0, searchItem ? 15 : 16);
  if (searchItem) paletteItems.push(searchItem);
  if (paletteSelectedIdx >= paletteItems.length) paletteSelectedIdx = 0;

  const box = document.getElementById('palette-results');
  box.innerHTML = '';
  paletteItems.forEach((it, idx) => {
    const row = document.createElement('div');
    row.className = 'pal-row' + (idx === paletteSelectedIdx ? ' selected' : '');
    row.innerHTML = `
      <div style="min-width:0;flex:1;">
        <div class="list-item-title">${escapeHtml(it.title)}</div>
        <div class="list-item-sub">${escapeHtml(it.sub)}</div>
      </div>
      <span class="pal-tag">${escapeHtml(it.tag)}</span>
    `;
    row.addEventListener('click', () => {
      closeCommandPalette();
      it.run();
    });
    box.appendChild(row);
  });
}

// --- Browser Feature Actions ---

async function toggleVerticalTabs() {
  if (!snapshot) return;
  const next = { ...snapshot.settings, vertical_tabs: !snapshot.settings.vertical_tabs };
  const snap = await invoke('update_settings', { settings: next });
  applySnapshot(snap);
  showToast(tr(next.vertical_tabs ? 'Vertical tabs enabled' : 'Horizontal tabs enabled'));
}

async function copyCleanActiveUrl() {
  const t = activeTab();
  if (!t || !t.url || t.url === 'moon://newtab') return;
  const clean = await invoke('clean_url', { url: t.url });
  await navigator.clipboard.writeText(clean);
  showToast(clean !== t.url ? 'Copied clean URL (tracking params removed)' : 'URL copied');
}

function translateActivePage() {
  if (typeof translateActivePageSmart === 'function') { translateActivePageSmart(); return; }
  const t = activeTab();
  if (!t || !t.url || !t.url.startsWith('http')) {
    showToast('Open a webpage first to translate');
    return;
  }
  const tl = (snapshot && snapshot.settings && snapshot.settings.translate_target_lang) || 'en';
  const trUrl = `https://translate.google.com/translate?sl=auto&tl=${encodeURIComponent(tl)}&u=${encodeURIComponent(t.url)}`;
  invoke('create_tab', { url: trUrl, incognito: t.incognito }).then(applySnapshot);
}

async function takeScreenshot(fullPage) {
  const dest = await dialog.save({
    defaultPath: fullPage ? 'moonbrowser-fullpage.png' : 'moonbrowser-screenshot.png',
    filters: [{ name: 'PNG Image', extensions: ['png'] }],
  });
  if (!dest) return;
  try {
    await invoke('capture_screenshot', { path: dest, fullPage });
    showToast(fullPage ? 'Full-page screenshot saved' : 'Screenshot saved');
  } catch (e) {
    showToast('Screenshot failed: ' + e);
  }
}

async function savePageAsPdf() {
  const dest = await dialog.save({
    defaultPath: 'moonbrowser-page.pdf',
    filters: [{ name: 'PDF Document', extensions: ['pdf'] }],
  });
  if (!dest) return;
  try {
    await invoke('save_page_pdf', { path: dest });
    showToast('Saved page as PDF');
  } catch (e) {
    showToast('PDF failed: ' + e);
  }
}

function changeZoom(delta) {
  const cur = (snapshot && snapshot.active_site_zoom) || 1.0;
  const next = Math.max(0.5, Math.min(3.0, Math.round((cur + delta) * 100) / 100));
  invoke('set_site_zoom', { zoom: next }).then((snap) => {
    applySnapshot(snap);
    showToast(`Page zoom: ${Math.round(next * 100)}%`);
  });
}

function openFindBar() {
  findBarOpen = true;
  document.getElementById('find-bar').classList.remove('hidden');
  syncLayoutInsets(true);
  const inp = document.getElementById('find-input');
  inp.focus();
  inp.select();
}

function closeFindBar() {
  if (!findBarOpen) return;
  findBarOpen = false;
  document.getElementById('find-bar').classList.add('hidden');
  invoke('find_in_page', { query: '', forward: true });
  syncLayoutInsets(true);
}

function visibleTabCycle() {
  if (!snapshot) return [];
  const activeWs = snapshot.active_workspace_id || 'general';
  const groupMap = new Map((snapshot.tab_groups || []).map(g => [g.id, g]));
  const tabs = snapshot.is_ghost_window
    ? snapshot.tabs
    : snapshot.tabs.filter(t => (t.workspace_id || 'general') === activeWs);
  return tabs.filter(t => {
    const grp = t.group_id ? groupMap.get(t.group_id) : null;
    if (grp && grp.collapsed && t.id !== snapshot.active_tab_id && t.id !== snapshot.secondary_tab_id) return false;
    return true;
  });
}

function switchTabByOffset(delta) {
  const tabs = visibleTabCycle();
  if (tabs.length < 2) return;
  const idx = tabs.findIndex(t => t.id === snapshot.active_tab_id);
  const nextIdx = (idx + delta + tabs.length) % tabs.length;
  invoke('switch_tab', { tabId: tabs[nextIdx].id }).then(applySnapshot);
}

function switchTabByNumber(n) {
  if (!snapshot || snapshot.tabs.length === 0) return;
  const idx = n === 9 ? snapshot.tabs.length - 1 : Math.min(n - 1, snapshot.tabs.length - 1);
  invoke('switch_tab', { tabId: snapshot.tabs[idx].id }).then(applySnapshot);
}

/// New tab: put the caret in the address bar (text selected) right away. Native focus is moved
/// back from any tab WebView first, then focus is applied again on the next frame so nothing
/// re-takes it after the tab is attached.
function focusAddressBar() {
  const omnibox = document.getElementById('omnibox');
  if (!omnibox) return;
  const apply = () => { omnibox.focus(); omnibox.select(); };
  apply();
  invoke('focus_chrome_ui').catch(() => {}).finally(() => {
    apply();
    requestAnimationFrame(apply);
  });
}

function openNewTab(incognito) {
  return invoke('create_tab', { url: null, incognito }).then((snap) => {
    applySnapshot(snap);
    focusAddressBar();
  });
}

function handleShortcutAction(act) {
  const omnibox = document.getElementById('omnibox');
  switch (act) {
    case 'new_tab':
      playUiSound('new_tab');
      openNewTab(false);
      break;
    case 'new_incognito':
      playUiSound('new_tab');
      openNewTab(true);
      break;
    case 'new_ghost':
      playUiSound('new_tab');
      invoke('open_ghost_window').catch(e => showToast('Ghost Window error: ' + e));
      break;
    case 'reopen_closed':
      invoke('reopen_closed_tab').then(applySnapshot);
      break;
    case 'duplicate_tab': {
      const t = activeTab();
      if (t) invoke('duplicate_tab', { tabId: t.id }).then(applySnapshot);
      break;
    }
    case 'close_tab': {
      const t = activeTab();
      if (t) {
        playUiSound('close_tab');
        invoke('close_tab', { tabId: t.id }).then(applySnapshot);
      }
      break;
    }
    case 'cmd_palette':
      if (paletteOpen) closeCommandPalette();
      else openCommandPalette(false);
      break;
    case 'tab_search':
      openCommandPalette(true);
      break;
    case 'focus_omnibox':
      closeCommandPalette();
      focusAddressBar();
      break;
    case 'find_in_page':
      openFindBar();
      break;
    case 'find_next':
    case 'find_prev': {
      if (!findBarOpen) openFindBar();
      const q = document.getElementById('find-input')?.value || '';
      invoke('find_in_page', { query: q, forward: act !== 'find_prev' });
      break;
    }
    case 'panel_history':
      togglePanel('history');
      break;
    case 'panel_downloads':
      togglePanel('downloads');
      break;
    case 'devtools_toggle':
      if (typeof window.moonToggleDevTools === 'function') window.moonToggleDevTools();
      break;
    case 'devtools_elements':
      if (typeof window.moonOpenDevTools === 'function') window.moonOpenDevTools('elements', { forceOpen: true });
      break;
    case 'devtools_console':
      if (typeof window.moonOpenDevTools === 'function') window.moonOpenDevTools('console', { forceOpen: true });
      break;
    case 'devtools_picker':
      if (typeof window.moonOpenDevTools === 'function') window.moonOpenDevTools('elements', { forceOpen: true, startPicker: true });
      break;
    case 'open_bookmarks_manager':
      openInternalPage('moon://bookmarks');
      break;
    case 'bookmark':
      document.getElementById('btn-bookmark-star').click();
      break;
    case 'print':
      invoke('print_page');
      break;
    case 'mute_tab':
      invoke('toggle_mute_tab', { tabId: null }).then(applySnapshot);
      break;
    case 'copy_clean_url':
      copyCleanActiveUrl();
      break;
    case 'reload':
      invoke('nav_reload');
      break;
    case 'toggle_fullscreen':
      invoke('toggle_fullscreen');
      break;
    case 'exit_fullscreen':
      invoke('exit_fullscreen');
      break;
    case 'zoom_in':
      changeZoom(0.1);
      break;
    case 'zoom_out':
      changeZoom(-0.1);
      break;
    case 'zoom_reset':
      invoke('set_site_zoom', { zoom: 1.0 }).then(applySnapshot);
      break;
    case 'next_tab':
      switchTabByOffset(1);
      break;
    case 'prev_tab':
      switchTabByOffset(-1);
      break;
    case 'nav_back':
      invoke('nav_back');
      break;
    case 'nav_forward':
      invoke('nav_forward');
      break;
    default:
      if (act && act.startsWith('tab_')) {
        const n = parseInt(act.slice(4), 10);
        if (n >= 1 && n <= 9) switchTabByNumber(n);
      }
  }
}

// --- Save Password Banner ---

async function savePendingPasswordNow() {
  if (!pendingSavePwd) return;
  const st = await invoke('vault_status');
  if (!st.unlocked) {
    openPanel = 'vault';
    document.getElementById('side-panel').classList.remove('hidden');
    renderChrome();
    renderPanel();
    showToast('Unlock or create vault to save password');
    return;
  }
  await invoke('vault_upsert', {
    id: null,
    origin: pendingSavePwd.origin,
    username: pendingSavePwd.username,
    password: pendingSavePwd.password,
    notes: '',
  });
  pendingSavePwd = null;
  document.getElementById('save-pwd-banner').classList.add('hidden');
  syncLayoutInsets();
  showToast('Password saved to vault');
  if (openPanel === 'vault') renderPanel();
}

// --- Event Wiring ---

function bindToolbarEvents() {
  // Moon menu button
  document.getElementById('btn-moon-menu').addEventListener('click', async () => {
    const r = document.getElementById('btn-moon-menu').getBoundingClientRect();
    const action = await invoke('show_moon_menu', { x: r.left, y: r.bottom + 2 });
    if (!action) return;
    if (action === 'new_tab') handleShortcutAction('new_tab');
    else if (action === 'new_incognito') handleShortcutAction('new_incognito');
    else if (action === 'new_ghost') handleShortcutAction('new_ghost');
    else if (action === 'reopen_closed') handleShortcutAction('reopen_closed');
    else if (action === 'cmd_palette') openCommandPalette(false);
    else if (action === 'split_screen') invoke('toggle_split_screen', { tabId: null }).then(applySnapshot);
    else if (action === 'vertical_tabs') toggleVerticalTabs();
    else if (action === 'moon_control') togglePanel('control');
    else if (action === 'reader_mode') invoke('toggle_reader_mode');
    else if (action === 'shot_visible') takeScreenshot(false);
    else if (action === 'shot_full') takeScreenshot(true);
    else if (action === 'translate') translateActivePage();
    else if (action === 'qr_code') togglePanel('qr');
    else if (action === 'print_pdf') invoke('print_page');
    else if (action === 'sleep_tabs') {
      const count = await invoke('sleep_inactive_tabs_now');
      showToast(count > 0 ? tr('Slept {n} inactive tab(s)').replace('{n}', String(count)) : tr('No inactive tabs to sleep'));
      refreshSnapshot();
    } else if (action === 'exit') invoke('win_close');
    else if (action === 'extensions') togglePanel('extensions');
    else if (action === 'whats_new') openInternalPage('moon://whatsnew');
    else if (action === 'gaming_hub' || action === 'ai_hub') {
      const mod = action === 'gaming_hub' ? 'gaming' : 'ai';
      const url = mod === 'gaming' ? 'moon://gaming' : mod === 'movies' ? 'moon://movies' : 'moon://ai';
      if (!(snapshot.settings.enabled_mods || []).includes(mod)) {
        try { applySnapshot(await invoke('set_mod_enabled', { name: mod, enabled: true })); } catch (e) { showToast(String(e)); }
      }
      openInternalPage(url);
    }
    else if (['bookmarks', 'history', 'downloads', 'vault', 'settings'].includes(action)) {
      togglePanel(action);
    }
  });

  // Window controls
  document.getElementById('btn-win-min').addEventListener('click', () => invoke('win_minimize'));
  document.getElementById('btn-win-max').addEventListener('click', () => invoke('win_toggle_maximize'));
  document.getElementById('btn-win-close').addEventListener('click', () => invoke('win_close'));

  const dragSpacer = document.getElementById('tab-drag-spacer');
  dragSpacer.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    if (e.detail === 2) {
      e.preventDefault();
      invoke('win_toggle_maximize');
    } else {
      invoke('win_start_dragging');
    }
  });
  dragSpacer.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    invoke('win_show_system_menu', { x: e.clientX, y: e.clientY });
  });

  // Tabs & vertical rail buttons
  const newTabBtnEl = document.getElementById('btn-new-tab');
  newTabBtnEl.addEventListener('click', () => handleShortcutAction('new_tab'));
  newTabBtnEl.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    openContainerNewTabMenu(e.clientX, e.clientY);
  });
  document.getElementById('btn-new-incognito').addEventListener('click', () => handleShortcutAction('new_incognito'));
  const vrailNewEl = document.getElementById('btn-vrail-new');
  vrailNewEl.addEventListener('click', () => handleShortcutAction('new_tab'));
  vrailNewEl.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    openContainerNewTabMenu(e.clientX, e.clientY);
  });
  const wsBtnEl = document.getElementById('btn-workspace');
  if (wsBtnEl) wsBtnEl.addEventListener('click', () => openWorkspacePopover(wsBtnEl));
  const vWsBtnEl = document.getElementById('btn-vrail-ws');
  if (vWsBtnEl) vWsBtnEl.addEventListener('click', () => openWorkspacePopover(vWsBtnEl));
  document.getElementById('btn-vrail-incog').addEventListener('click', () => handleShortcutAction('new_incognito'));
  document.getElementById('btn-vrail-search').addEventListener('click', () => openCommandPalette(true));

  // Navigation
  document.getElementById('btn-back').addEventListener('click', () => invoke('nav_back'));
  document.getElementById('btn-forward').addEventListener('click', () => invoke('nav_forward'));
  document.getElementById('btn-reload').addEventListener('click', () => {
    const t = activeTab();
    if (t && t.loading) invoke('nav_stop');
    else invoke('nav_reload');
  });

  const omnibox = document.getElementById('omnibox');
  omnibox.addEventListener('focus', () => {
    omnibox.select();
    ensureOmniboxHistory();
  });
  omnibox.addEventListener('input', () => scheduleOmniboxSuggest());
  omnibox.addEventListener('blur', () => {
    setTimeout(() => hideOmniboxSuggest(), 120);
  });
  omnibox.addEventListener('keydown', (e) => {
    if (omniboxSuggestOpen && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault();
      moveOmniboxSuggest(e.key === 'ArrowDown' ? 1 : -1);
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      hideOmniboxSuggest();
      const tab = activeTab();
      omnibox.value = !tab || tab.url === 'moon://newtab' ? '' : (tab.url || '');
      omnibox.blur();
      return;
    }
    if (e.key === 'Enter') {
      pendingHttpsWarning = null;
      document.getElementById('https-overlay').classList.add('hidden');
      syncLayoutInsets();
      const picked = omniboxSuggestOpen && omniboxSuggestIdx >= 0 ? omniboxSuggestItems[omniboxSuggestIdx] : null;
      const background = e.ctrlKey || e.metaKey;
      hideOmniboxSuggest();
      if (background && picked) {
        moonOpenLibraryUrl(picked.url, moonMiddleOpensBackground() ? 'bg' : 'new');
      } else if (picked && picked.kind === 'tab' && picked.tabId) {
        invoke('switch_tab', { tabId: picked.tabId }).then(applySnapshot);
      } else {
        invoke('navigate', { input: picked ? picked.url : omnibox.value }).then(applySnapshot);
      }
      omnibox.blur();
    }
  });

  document.getElementById('btn-zoom-badge').addEventListener('click', () => {
    invoke('set_site_zoom', { zoom: 1.0 }).then(applySnapshot);
  });
  document.getElementById('btn-copy-clean').addEventListener('click', copyCleanActiveUrl);
const btnReaderMode = document.getElementById('btn-reader-mode');
if (btnReaderMode) btnReaderMode.addEventListener('click', () => invoke('toggle_reader_mode').catch(() => {}));
const btnCinema = document.getElementById('btn-cinema-dimmer');
if (btnCinema) btnCinema.addEventListener('click', () => invoke('toggle_cinema_dimmer').catch(() => {}));
const btnCopyMd = document.getElementById('btn-copy-markdown');
if (btnCopyMd) btnCopyMd.addEventListener('click', () => invoke('copy_page_as_markdown').catch(() => {}));
const tabBoostLevels = new Map();
const btnAudioBoost = document.getElementById('btn-audio-boost');
if (btnAudioBoost) btnAudioBoost.addEventListener('click', () => {
  const t = activeTab();
  const tid = t ? t.id : 'active';
  const steps = [100, 125, 150, 175, 200];
  const cur = tabBoostLevels.get(tid) || 100;
  const next = steps[(steps.indexOf(cur) + 1) % steps.length];
  tabBoostLevels.set(tid, next);
  btnAudioBoost.textContent = '🔊 ' + next + '%';
  btnAudioBoost.classList.toggle('active-btn', next > 100);
  invoke('set_active_audio_boost', { percent: next }).catch(() => {});
});
  document.getElementById('btn-bookmark-star').addEventListener('click', async () => {
    const t = activeTab();
    if (!t || !t.url || t.url === 'moon://newtab') return;
    snapshot.bookmarks = await invoke('toggle_bookmark', { title: t.title || t.url, url: t.url });
    renderChrome();
    if (openPanel === 'bookmarks') renderPanel();
  });

  // Shield, Command Palette, Split Screen, Moon Control, Sleep, Panels
  document.getElementById('btn-shield').addEventListener('click', () => togglePanel('shields'));
  document.getElementById('btn-cmd-palette').addEventListener('click', () => openCommandPalette(false));
  const btnAudioPop = document.getElementById('btn-audio-pop');
  if (btnAudioPop) btnAudioPop.addEventListener('click', (e) => { e.stopPropagation(); toggleAudioPopover(btnAudioPop); });
  document.getElementById('btn-split-screen').addEventListener('click', () => {
    invoke('toggle_split_screen', { tabId: null }).then(applySnapshot);
  });
  document.getElementById('btn-panel-control').addEventListener('click', () => togglePanel('control'));
  document.getElementById('btn-sleep-now').addEventListener('click', async () => {
    const count = await invoke('sleep_inactive_tabs_now');
    showToast(count > 0 ? tr('Slept {n} inactive tab(s)').replace('{n}', String(count)) : tr('No inactive tabs to sleep'));
    refreshSnapshot();
  });
  document.getElementById('btn-panel-bookmarks').addEventListener('click', () => togglePanel('bookmarks'));
  document.getElementById('btn-panel-history').addEventListener('click', () => togglePanel('history'));
  document.getElementById('btn-panel-downloads').addEventListener('click', () => togglePanel('downloads'));
  document.getElementById('btn-panel-vault').addEventListener('click', () => togglePanel('vault'));
  document.getElementById('btn-panel-settings').addEventListener('click', () => togglePanel('settings'));
  const netPillEl = document.getElementById('net-status-pill');
  if (netPillEl) netPillEl.addEventListener('click', () => { settingsActiveCat = 'privacy'; openSettingsPage(); });
  document.getElementById('btn-close-panel').addEventListener('click', () => togglePanel(openPanel));

  // NTP search & add speed dial
  const ntpSearch = document.getElementById('ntp-search');
  const goNtp = () => {
    const q = ntpSearch.value.trim();
    if (!q) return;
    ntpSearch.value = '';
    invoke('navigate', { input: q }).then(applySnapshot);
  };
  document.getElementById('btn-ntp-go').addEventListener('click', goNtp);
  ntpSearch.addEventListener('keydown', (e) => { if (e.key === 'Enter') goNtp(); });
  document.getElementById('btn-ntp-add-cancel').addEventListener('click', () => {
    document.getElementById('ntp-add-box').classList.add('hidden');
  });
  document.getElementById('btn-ntp-add-save').addEventListener('click', async () => {
    const title = document.getElementById('ntp-add-title').value.trim();
    const url = document.getElementById('ntp-add-url').value.trim();
    if (!url) { showToast(tr('Enter a shortcut address')); return; }
    if (typeof moonShortcutAddressOk === 'function' && !moonShortcutAddressOk(url)) {
      showToast(tr('Shortcut address is not allowed'));
      return;
    }
    const snap = await invoke('add_speed_dial', { title, url });
    document.getElementById('ntp-add-title').value = '';
    document.getElementById('ntp-add-url').value = '';
    document.getElementById('ntp-add-box').classList.add('hidden');
    applySnapshot(snap);
  });

  // Find bar
  const findInp = document.getElementById('find-input');
  let findDebounce = null;
  findInp.addEventListener('input', () => {
    clearTimeout(findDebounce);
    findDebounce = setTimeout(() => {
      invoke('find_in_page', { query: findInp.value, forward: true });
    }, 140);
  });
  findInp.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      invoke('find_in_page', { query: findInp.value, forward: !e.shiftKey });
    } else if (e.key === 'Escape') {
      closeFindBar();
    }
  });
  document.getElementById('btn-find-next').addEventListener('click', () => invoke('find_in_page', { query: findInp.value, forward: true }));
  document.getElementById('btn-find-prev').addEventListener('click', () => invoke('find_in_page', { query: findInp.value, forward: false }));
  document.getElementById('btn-find-close').addEventListener('click', closeFindBar);

  // Command palette input & overlay dismiss
  const palOv = document.getElementById('cmd-palette-overlay');
  const palInp = document.getElementById('palette-input');
  palOv.addEventListener('click', (e) => {
    if (e.target === palOv) closeCommandPalette();
  });
  palInp.addEventListener('input', () => {
    paletteSelectedIdx = 0;
    renderPaletteResults(palInp.value);
  });
  palInp.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      closeCommandPalette();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      movePaletteSelection(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      movePaletteSelection(-1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const item = paletteItems[paletteSelectedIdx];
      closeCommandPalette();
      if (item) item.run();
    }
  });

  // Save password banner actions
  document.getElementById('btn-save-pwd-confirm').addEventListener('click', savePendingPasswordNow);
  document.getElementById('btn-save-pwd-dismiss').addEventListener('click', () => {
    pendingSavePwd = null;
    document.getElementById('save-pwd-banner').classList.add('hidden');
    syncLayoutInsets();
  });

  // Default browser prompt banner actions
  document.getElementById('btn-def-browser-set').addEventListener('click', async () => {
    try {
      await invoke('open_default_browser_settings');
      defaultPromptDismissedSession = true;
      updateDefaultBrowserBanner();
      syncLayoutInsets();
      showToast(tr('Select MoonBrowser in Windows Default Apps'));
    } catch (err) {
      showToast(String(err));
    }
  });
  document.getElementById('btn-def-browser-later').addEventListener('click', () => {
    defaultPromptDismissedSession = true;
    updateDefaultBrowserBanner();
    syncLayoutInsets();
  });
  document.getElementById('btn-def-browser-never').addEventListener('click', async () => {
    defaultPromptDismissedSession = true;
    const snap = await invoke('dismiss_default_browser_prompt');
    applySnapshot(snap);
  });
  window.addEventListener('focus', async () => {
    if (!snapshot || snapshot.is_ghost_window || snapshot.is_default_browser) return;
    try {
      const isDef = await invoke('check_default_browser');
      if (isDef && snapshot) {
        snapshot.is_default_browser = true;
        updateDefaultBrowserBanner();
        syncLayoutInsets();
      }
    } catch (_) {}
  });

  bindUpdateModal();

  // Crash recovery banner actions
  document.getElementById('btn-crash-restore').addEventListener('click', async () => {
    const snap = await invoke('restore_crashed_session');
    applySnapshot(snap);
    showToast('Previous session restored');
  });
  document.getElementById('btn-crash-dismiss').addEventListener('click', async () => {
    const snap = await invoke('dismiss_crash_recovery');
    applySnapshot(snap);
  });

  // Tab hang / crash prompt actions (Reload / Kill / Wait)
  document.getElementById('btn-tab-hang-reload').addEventListener('click', async () => {
    if (!pendingTabHang) return;
    const tid = pendingTabHang.tab_id;
    pendingTabHang = null;
    document.getElementById('tab-hang-overlay').classList.add('hidden');
    syncLayoutInsets();
    const snap = await invoke('reload_hung_tab', { tabId: tid });
    applySnapshot(snap);
    showToast('Reloading tab cleanly...');
  });
  document.getElementById('btn-tab-hang-kill').addEventListener('click', async () => {
    if (!pendingTabHang) return;
    const tid = pendingTabHang.tab_id;
    pendingTabHang = null;
    document.getElementById('tab-hang-overlay').classList.add('hidden');
    syncLayoutInsets();
    const snap = await invoke('kill_hung_tab', { tabId: tid });
    applySnapshot(snap);
    showToast('Unresponsive tab killed');
  });
  document.getElementById('btn-tab-hang-wait').addEventListener('click', () => {
    pendingTabHang = null;
    document.getElementById('tab-hang-overlay').classList.add('hidden');
    syncLayoutInsets();
  });

  // HTTPS-only interstitial actions
  document.getElementById('btn-https-upgrade').addEventListener('click', () => {
    if (!pendingHttpsWarning) return;
    const upgraded = pendingHttpsWarning.url.replace(/^http:\/\//i, 'https://');
    pendingHttpsWarning = null;
    document.getElementById('https-overlay').classList.add('hidden');
    syncLayoutInsets();
    invoke('navigate', { input: upgraded }).then(applySnapshot);
  });
  document.getElementById('btn-https-proceed').addEventListener('click', () => {
    if (!pendingHttpsWarning) return;
    const { tab_id, url } = pendingHttpsWarning;
    pendingHttpsWarning = null;
    document.getElementById('https-overlay').classList.add('hidden');
    syncLayoutInsets();
    invoke('proceed_http', { tabId: tab_id, url });
  });
  document.getElementById('btn-https-back').addEventListener('click', () => {
    pendingHttpsWarning = null;
    document.getElementById('https-overlay').classList.add('hidden');
    syncLayoutInsets();
    const cur = activeTab();
    if (cur && cur.can_go_back) invoke('nav_back');
    else invoke('navigate', { input: 'moon://newtab' }).then(applySnapshot);
  });

  // Moon SafeGuard interstitial actions
  document.getElementById('btn-safeguard-back').addEventListener('click', () => {
    pendingSafeGuardWarning = null;
    document.getElementById('safeguard-overlay').classList.add('hidden');
    syncLayoutInsets();
    const cur = activeTab();
    if (cur && cur.can_go_back) {
      invoke('nav_back');
    } else {
      invoke('navigate', { input: 'moon://newtab' }).then(applySnapshot);
    }
  });
  document.getElementById('btn-safeguard-proceed').addEventListener('click', () => {
    if (!pendingSafeGuardWarning) return;
    const { tab_id, url } = pendingSafeGuardWarning;
    pendingSafeGuardWarning = null;
    document.getElementById('safeguard-overlay').classList.add('hidden');
    syncLayoutInsets();
    invoke('proceed_safeguard', { tabId: tab_id, url });
  });

  // Dangerous download warning actions
  document.getElementById('btn-danger-dl-keep-blocked').addEventListener('click', () => {
    pendingDangerDownload = null;
    document.getElementById('danger-dl-overlay').classList.add('hidden');
    syncLayoutInsets();
    showToast('Dangerous download blocked');
  });
  document.getElementById('btn-danger-dl-allow').addEventListener('click', () => {
    if (!pendingDangerDownload) return;
    const { tab_id, url } = pendingDangerDownload;
    pendingDangerDownload = null;
    document.getElementById('danger-dl-overlay').classList.add('hidden');
    syncLayoutInsets();
    invoke('approve_dangerous_download', { tabId: tab_id, url });
  });

  // Global browser keyboard shortcuts when toolbar has focus
  window.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key === ',') { e.preventDefault(); openSettingsPage(); return; }
    const k = e.key.toLowerCase();
    if (e.key === 'F11') {
      e.preventDefault();
      invoke('toggle_fullscreen');
      return;
    }
    if (e.key === 'Escape') {
      if (document.body.classList.contains('browser-fullscreen')) {
        e.preventDefault();
        invoke('exit_fullscreen');
        return;
      }
      const httpsOverlay = document.getElementById('https-overlay');
      const safeguardOverlay = document.getElementById('safeguard-overlay');
      const dangerOverlay = document.getElementById('danger-dl-overlay');
      const hangOverlay = document.getElementById('tab-hang-overlay');
      if (httpsOverlay && !httpsOverlay.classList.contains('hidden')) {
        document.getElementById('btn-https-back')?.click();
        return;
      }
      if (safeguardOverlay && !safeguardOverlay.classList.contains('hidden')) {
        document.getElementById('btn-safeguard-back')?.click();
        return;
      }
      if (dangerOverlay && !dangerOverlay.classList.contains('hidden')) {
        document.getElementById('btn-danger-dl-keep-blocked')?.click();
        return;
      }
      if (hangOverlay && !hangOverlay.classList.contains('hidden')) {
        document.getElementById('btn-tab-hang-wait')?.click();
        return;
      }
      if (pendingUpdatePrompt) closeUpdateModal();
      else if (paletteOpen) closeCommandPalette();
      else if (omniboxSuggestOpen) hideOmniboxSuggest();
      else if (findBarOpen) closeFindBar();
      else if (openPanel) togglePanel(openPanel);
      return;
    }
    if (e.ctrlKey && !e.shiftKey && k === 't') { e.preventDefault(); handleShortcutAction('new_tab'); }
    else if (e.ctrlKey && e.shiftKey && k === 't') { e.preventDefault(); handleShortcutAction('reopen_closed'); }
    else if (e.ctrlKey && e.shiftKey && k === 'd') { e.preventDefault(); handleShortcutAction('duplicate_tab'); }
    else if (e.ctrlKey && e.shiftKey && k === 'n') { e.preventDefault(); handleShortcutAction('new_incognito'); }
    else if (e.ctrlKey && e.shiftKey && k === 'g') { e.preventDefault(); handleShortcutAction('new_ghost'); }
    else if (e.ctrlKey && k === 'w') { e.preventDefault(); handleShortcutAction('close_tab'); }
    else if (e.ctrlKey && !e.shiftKey && k === 'k') { e.preventDefault(); handleShortcutAction('cmd_palette'); }
    else if (e.ctrlKey && e.shiftKey && k === 'a') { e.preventDefault(); handleShortcutAction('tab_search'); }
    else if ((e.ctrlKey && k === 'l') || (e.altKey && k === 'd') || e.key === 'F6') { e.preventDefault(); handleShortcutAction('focus_omnibox'); }
    else if (e.ctrlKey && k === 'f') { e.preventDefault(); handleShortcutAction('find_in_page'); }
    else if (e.key === 'F3' || (e.ctrlKey && k === 'g')) {
      e.preventDefault();
      if (!findBarOpen) openFindBar();
      const q = document.getElementById('find-input')?.value || '';
      invoke('find_in_page', { query: q, forward: !e.shiftKey });
    }
    else if (e.ctrlKey && e.shiftKey && k === 'r') { e.preventDefault(); handleShortcutAction('reader_mode'); }
    else if ((e.ctrlKey && !e.shiftKey && k === 'r') || e.key === 'F5') { e.preventDefault(); handleShortcutAction('reload'); }
    else if (e.ctrlKey && k === 'h') { e.preventDefault(); handleShortcutAction('panel_history'); }
    else if (e.ctrlKey && k === 'j') { e.preventDefault(); handleShortcutAction('panel_downloads'); }
    else if (e.ctrlKey && k === 'd') { e.preventDefault(); handleShortcutAction('bookmark'); }
    else if (e.ctrlKey && k === 'p') { e.preventDefault(); handleShortcutAction('print'); }
    else if (e.ctrlKey && k === 'm') { e.preventDefault(); handleShortcutAction('mute_tab'); }
    else if (e.key === 'F12') { e.preventDefault(); handleShortcutAction('devtools_toggle'); }
    else if (e.ctrlKey && e.shiftKey && k === 'i') { e.preventDefault(); handleShortcutAction('devtools_elements'); }
    else if (e.ctrlKey && e.shiftKey && k === 'j') { e.preventDefault(); handleShortcutAction('devtools_console'); }
    else if (e.ctrlKey && e.shiftKey && k === 'c') { e.preventDefault(); handleShortcutAction('devtools_picker'); }
  else if (e.ctrlKey && e.shiftKey && k === 'o') { e.preventDefault(); handleShortcutAction('open_bookmarks_manager'); }
    else if (e.ctrlKey && (e.key === '=' || e.key === '+')) { e.preventDefault(); handleShortcutAction('zoom_in'); }
    else if (e.ctrlKey && e.key === '-') { e.preventDefault(); handleShortcutAction('zoom_out'); }
    else if (e.ctrlKey && e.key === '0') { e.preventDefault(); handleShortcutAction('zoom_reset'); }
    else if (e.ctrlKey && e.key === 'Tab') { e.preventDefault(); handleShortcutAction(e.shiftKey ? 'prev_tab' : 'next_tab'); }
    else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); handleShortcutAction('nav_back'); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); handleShortcutAction('nav_forward'); }
    else if (e.ctrlKey && !e.shiftKey && /^[1-9]$/.test(e.key)) { e.preventDefault(); handleShortcutAction('tab_' + e.key); }
  });
}

function closeAudioPopover() {
  const el = document.getElementById('audio-popover');
  if (el) el.remove();
  if (typeof moonSyncMenuHole === 'function') moonSyncMenuHole();
}

const AUDIO_OUTPUT_PROBLEMS = {
  missing: 'This audio device is not connected. Sound plays on the default device.',
  insecure: 'This page has no secure connection (https), so its sound stays on the default device.',
  embedded: 'Players embedded from other sites stay on the default device.',
  blocked: 'This page did not accept the audio device, so its sound stays on the default device. If this happens on every site, restart MoonBrowser.',
  private: 'Private tabs and Ghost Windows always play on the default device.',
};

/** Why the tab does not play on its chosen device, or '' when it does. */
async function audioOutputProblem(tabId) {
  const state = await invoke('tab_audio_output_state', { tabId }).catch(() => 'ok');
  return AUDIO_OUTPUT_PROBLEMS[state] ? tr(AUDIO_OUTPUT_PROBLEMS[state]) : '';
}

/** Tell the user where the tab plays now. */
async function announceAudioOutput(tabId, device, name) {
  const problem = await audioOutputProblem(tabId);
  showToast(problem || (device ? ('Audio → ' + name) : tr('Audio → Default')));
  return problem;
}

async function toggleAudioPopover(anchor) {
  const existing = document.getElementById('audio-popover');
  if (existing) { closeAudioPopover(); return; }
  const tab = activeTab();
  if (!tab) return;
  const [vol, devs, curDev] = await Promise.all([
    invoke('get_tab_volume', { tabId: tab.id }).catch(() => 100),
    invoke('list_audio_outputs').catch(() => []),
    invoke('get_tab_audio_output', { tabId: tab.id }).catch(() => ''),
  ]);
  const pop = document.createElement('div');
  pop.id = 'audio-popover';
  pop.className = 'moon-pop moon-audio-pop';
  pop.innerHTML = `
    <div class="ap-head">
      <span>${escapeHtml(tr('Tab Volume'))}</span>
      <button id="audio-vol-val" class="ap-vol-badge" title="${escapeHtml(tr('Click to reset to 100%'))}">${vol}%</button>
    </div>
    <div class="ap-slider-row">
      <input id="audio-vol-slider" type="range" min="0" max="200" step="1" value="${vol}" aria-label="${escapeHtml(tr('Tab Volume'))}" />
    </div>
    <div class="ap-ticks"><span>0%</span><span>100%</span><span>200%</span></div>
    <div>
      <div class="ap-section-label">${escapeHtml(tr('Audio Output'))}</div>
      <select id="sel-audio-output">
        <option value="" ${!curDev ? 'selected' : ''}>${escapeHtml(tr('Default (follow browser setting)'))}</option>
        ${(devs || []).map(d => `<option value="${escapeHtml(d.id)}" ${curDev === d.id ? 'selected' : ''}>${escapeHtml(d.name)}</option>`).join('')}
      </select>
    </div>
    <button id="btn-audio-pip" class="btn-secondary btn-sm ap-pip-btn">⧉ ${escapeHtml(tr('Picture-in-Picture'))}</button>
  `;
  document.body.appendChild(pop);
  const r = anchor.getBoundingClientRect();
  const pw = pop.offsetWidth || 292;
  const left = Math.max(8, Math.min(window.innerWidth - pw - 8, r.right - pw));
  pop.style.left = left + 'px';
  pop.style.top = (r.bottom + 6) + 'px';
  if (typeof moonSyncMenuHole === 'function') moonSyncMenuHole();

  const slider = pop.querySelector('#audio-vol-slider');
  const badge = pop.querySelector('#audio-vol-val');
  const applyVol = (v) => {
    const pct = Math.max(0, Math.min(200, Number(v) || 0));
    slider.value = String(pct);
    badge.textContent = pct + '%';
    invoke('set_tab_volume', { tabId: tab.id, percent: pct }).catch(() => {});
  };
  slider.addEventListener('input', () => applyVol(slider.value));
  badge.addEventListener('click', () => applyVol(100));

  const sel = pop.querySelector('#sel-audio-output');
  sel.addEventListener('change', async () => {
    const dev = sel.value || '';
    const name = sel.options[sel.selectedIndex]?.text || dev;
    await invoke('set_tab_audio_output', { tabId: tab.id, device: dev }).catch(() => {});
    await announceAudioOutput(tab.id, dev, name);
  });

  pop.querySelector('#btn-audio-pip').addEventListener('click', () => {
    closeAudioPopover();
    invoke('trigger_pip').catch(() => {});
  });
}

document.addEventListener('mousedown', (e) => {
  const el = document.getElementById('audio-popover');
  const btn = document.getElementById('btn-audio-pop');
  if (el && !el.contains(e.target) && (!btn || !btn.contains(e.target))) closeAudioPopover();
}, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeAudioPopover(); }, true);

async function init() {
  // Report true first-paint frame immediately (chrome shell is already painted)
  requestAnimationFrame(() => {
    invoke('report_first_paint').catch(() => {});
  });
  bindToolbarEvents();
  await refreshSnapshot();
  setMaximizedState(await invoke('win_is_maximized'));

  await listen('window-maximized', (event) => {
    setMaximizedState(Boolean(event.payload));
  });

  await listen('win-max-state', (event) => {
    const btnMax = document.getElementById('btn-win-max');
    if (!btnMax || !event.payload) return;
    btnMax.classList.toggle('win-hover', Boolean(event.payload.hovered));
    btnMax.classList.toggle('win-active', Boolean(event.payload.active));
  });

  await listen('shortcut', (event) => {
    handleShortcutAction(event.payload);
  });

  await listen('fullscreen-changed', (event) => {
    const isFs = Boolean(event.payload);
    document.body.classList.toggle('browser-fullscreen', isFs);
    if (!isFs) {
      requestAnimationFrame(() => syncLayoutInsets(true));
    }
  });

  await listen('find-result', (event) => {
    const el = document.getElementById('find-count');
    if (el && event.payload) {
      const total = event.payload.total || 0;
      el.textContent = event.payload.query ? `${total} ${total === 1 ? tr('match') : tr('matches')}` : tr('0 matches');
    }
  });

  // window.close() from a script-opened popup tab (e.g. a sign-in popup after it posts back)
  await listen('popup-close-request', (event) => {
    const tabId = event.payload;
    if (typeof tabId === 'string' && snapshot && snapshot.tabs.some(t => t.id === tabId)) {
      invoke('close_tab', { tabId }).then(applySnapshot);
    }
  });

  await listen('tabs-changed', () => {
    scheduleSnapshotRefresh();
  });

  await listen('pip-status', (event) => {
    const p = event.payload || {};
    if (!p.found) showToast(tr('No video found on this page'));
  });

  await listen('downloads-changed', () => {
    if (openPanel === 'downloads') renderPanel();
  });

  await listen('https-warning', (event) => {
    pendingHttpsWarning = event.payload;
    document.getElementById('https-warn-url').textContent = pendingHttpsWarning.url;
    document.getElementById('https-overlay').classList.remove('hidden');
    syncLayoutInsets();
  });

  await listen('safeguard-warning', (event) => {
    pendingSafeGuardWarning = event.payload;
    document.getElementById('safeguard-title').textContent = pendingSafeGuardWarning.title || 'Dangerous Site Blocked';
    document.getElementById('safeguard-detail').textContent = pendingSafeGuardWarning.detail || 'Moon SafeGuard blocked this site.';
    document.getElementById('safeguard-url').textContent = pendingSafeGuardWarning.url || '';
    document.getElementById('safeguard-code').textContent = `Moon SafeGuard · ${pendingSafeGuardWarning.code || 'BLOCKED'}`;
    document.getElementById('safeguard-overlay').classList.remove('hidden');
    syncLayoutInsets();
  });

  await listen('dangerous-download-warning', (event) => {
    pendingDangerDownload = event.payload;
    document.getElementById('danger-dl-file').textContent = `${pendingDangerDownload.filename} (from ${pendingDangerDownload.host})`;
    document.getElementById('danger-dl-url').textContent = pendingDangerDownload.url;
    document.getElementById('danger-dl-overlay').classList.remove('hidden');
    syncLayoutInsets();
  });

  await listen('ghost-tor-status', (event) => {
    updateGhostBannerUi(event.payload);
  });
  const ghostRetry = document.getElementById('btn-ghost-retry');
  if (ghostRetry) {
    ghostRetry.textContent = tr('Retry Ghost Window');
    ghostRetry.addEventListener('click', () => {
      invoke('retry_ghost_window').catch((e) => showToast(String(e)));
    });
  }

  await listen('import-progress', (event) => {
    onboardingImportProgress = event.payload;
    if (onboardingOpen && onboardingStep === 2 && onboardingImporting) {
      renderOnboarding();
    }
  });

  await listen('update-progress', (event) => {
    const p = event.payload || {};
    const pct = p.total > 0 ? Math.min(100, Math.round((p.received / p.total) * 100)) : 0;
    if (aboutUpdateBusy && aboutUpdateView && aboutUpdateView.querySelector('#upd-inline-stage')) {
      if (p.stage) aboutUpdateStage = p.stage;
      const ver = aboutUpdateAvailable() ? String(lastUpdateCheck.latest_version) : '';
      const fill = aboutUpdateView.querySelector('#upd-inline-fill');
      if (fill) fill.style.width = (aboutUpdateStage === 'downloading' ? pct : 100) + '%';
      aboutUpdateView.querySelector('#upd-inline-stage').textContent =
        aboutStageLabel(aboutUpdateStage, ver, aboutUpdateStage === 'downloading' ? pct : 0);
    }
    updEl('upd-bar-fill').style.width = pct + '%';
    updEl('upd-progress-text').textContent = p.total > 0
      ? `${pct}% · ${formatMB(p.received)} of ${formatMB(p.total)}`
      : formatMB(p.received || 0);
  });

  // Startup tab is a new-tab page -> type right away
  {
    const t = activeTab();
    if (t && t.url === 'moon://newtab' && !onboardingOpen) focusAddressBar();
  }

  // Update checks are strictly user-triggered (Settings -> About -> Check for Updates):
  // no network request is made at startup or in the background.
  bindFeatureEvents().catch(() => {});

  await listen('tab-hang-warning', (event) => {
    const ev = event.payload;
    if (!ev) return;
    pendingTabHang = ev;
    const isHung = ev.kind === 'hung';
    document.getElementById('tab-hang-title').textContent = isHung
      ? 'This Tab Is Unresponsive'
      : (ev.kind === 'browser_crashed' ? 'Browser Engine Restarted' : 'This Tab Crashed');
    document.getElementById('tab-hang-detail').textContent = isHung
      ? 'This page stopped responding. You can reload it cleanly, kill it to free CPU & RAM, or wait.'
      : 'The page process ended unexpectedly. Your session is autosaved locally — reload or close this tab.';
    document.getElementById('tab-hang-url').textContent = `${ev.title ? ev.title + ' — ' : ''}${ev.url || ''}`;
    document.getElementById('btn-tab-hang-wait').classList.toggle('hidden', !isHung);
    document.getElementById('tab-hang-overlay').classList.remove('hidden');
    syncLayoutInsets();
  });

  await listen('local-sync-event', (event) => {
    const ev = event.payload;
    if (!ev) return;
    lastSyncEvent = ev;
    showToast(ev.message || 'Local Wi-Fi Sync updated');
    if (ev.status === 'completed') refreshSnapshot();
    if (openPanel === 'sync') renderPanel();
  });

  await listen('local-sync-peers', () => {
    if (openPanel === 'sync') renderPanel();
  });

  await listen('save-password-prompt', (event) => {
    pendingSavePwd = event.payload;
    const text = document.getElementById('save-pwd-text');
    text.textContent = `Save login for ${pendingSavePwd.domain} (${pendingSavePwd.username || 'password'})?`;
    document.getElementById('save-pwd-banner').classList.remove('hidden');
    syncLayoutInsets();
  });

  window.addEventListener('resize', () => syncLayoutInsets(true));
  if (window.ResizeObserver) {
    new ResizeObserver(() => syncLayoutInsets(false)).observe(document.getElementById('chrome-top'));
  }
}

init();

// === Phase 2 Helpers: Workspace Switcher Popover & Container New-Tab Menu ===
function openContainerNewTabMenu(x, y) {
  if (!snapshot || snapshot.is_ghost_window || !Array.isArray(snapshot.containers) || !snapshot.containers.length) return;
  if (typeof moonOpenMenu !== 'function') return;
  const items = snapshot.containers.map(c => ({
    label: (c.icon ? c.icon + ' ' : '') + tr('New Container Tab') + ': ' + c.name,
    run: () => invoke('create_tab', { url: null, incognito: false, containerId: c.id }).then(applySnapshot),
  }));
  moonOpenMenu(items, x, y);
}

function openWorkspacePopover(anchorEl) {
  if (!snapshot || snapshot.is_ghost_window) return;
  if (typeof moonCloseMenus === 'function') moonCloseMenus();
  const existing = document.getElementById('moon-ws-popover');
  if (existing) {
    existing.remove();
    if (typeof moonSyncMenuHole === 'function') moonSyncMenuHole();
    return;
  }
  const pop = document.createElement('div');
  pop.id = 'moon-ws-popover';
  pop.className = 'moon-pop moon-ws-pop';
  const colors = ['#7c8cff', '#a855f7', '#10b981', '#f59e0b', '#fa1e4e', '#3b82f6'];
  let pickedColor = colors[1];
  function renderPop() {
    const wss = snapshot.workspaces || [];
    const activeId = snapshot.active_workspace_id || 'general';
    pop.innerHTML =
      '<div class="ws-pop-head"><span>' + escapeHtml(tr('Workspaces')) + '</span>' +
      '<span style="font-weight:500;text-transform:none;letter-spacing:0;">' + escapeHtml(tr('Auto-sleep on switch')) + '</span></div>' +
      '<div id="ws-pop-list" style="display:flex;flex-direction:column;gap:3px;">' +
      wss.map(w => {
        const count = (snapshot.tabs || []).filter(t => (t.workspace_id || 'general') === w.id).length;
        const isAct = w.id === activeId;
        return '<div class="ws-pop-row ' + (isAct ? 'active' : '') + '" data-wsid="' + escapeHtml(w.id) + '">' +
          '<span class="ws-dot" style="background:' + escapeHtml(w.color || '#7c8cff') + ';"></span>' +
          '<span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + escapeHtml(w.name) + '</span>' +
          '<span class="ws-pop-count">' + count + '</span>' +
          (w.id !== 'general' ? '<button class="ws-pop-del" data-del-ws="' + escapeHtml(w.id) + '" title="' + escapeHtml(tr('Delete Workspace')) + '">✕</button>' : '') +
          '</div>';
      }).join('') + '</div>' +
      '<div class="ws-pop-add"><div class="row" style="gap:6px;">' +
      '<input id="ws-new-name" type="text" placeholder="' + escapeHtml(tr('New workspace name...')) + '" style="flex:1;height:28px;font-size:12px;padding:0 8px;" />' +
      '<button id="ws-new-btn" class="btn-primary btn-sm">' + escapeHtml(tr('Add')) + '</button></div>' +
      '<div class="ws-color-row">' +
      colors.map(c => '<button type="button" class="ws-swatch ' + (c === pickedColor ? 'selected' : '') + '" data-color="' + c + '" style="background:' + c + ';"></button>').join('') +
      '</div></div>';
    pop.querySelectorAll('.ws-pop-row').forEach(row => {
      row.addEventListener('click', async (e) => {
        if (e.target.closest('.ws-pop-del')) return;
        const wsid = row.dataset.wsid;
        closePop();
        const snap = await invoke('switch_workspace', { workspaceId: wsid });
        applySnapshot(snap);
      });
    });
    pop.querySelectorAll('.ws-pop-del').forEach(btn => {
      btn.addEventListener('click', async (e) => {
        e.stopPropagation();
        const snap = await invoke('delete_workspace', { workspaceId: btn.dataset.delWs });
        applySnapshot(snap);
        renderPop();
      });
    });
    pop.querySelectorAll('.ws-swatch').forEach(sw => {
      sw.addEventListener('click', () => {
        pickedColor = sw.dataset.color;
        pop.querySelectorAll('.ws-swatch').forEach(x => x.classList.toggle('selected', x === sw));
      });
    });
    const addBtn = pop.querySelector('#ws-new-btn');
    const nameInp = pop.querySelector('#ws-new-name');
    const doAdd = async () => {
      const name = (nameInp?.value || '').trim();
      if (!name) return;
      closePop();
      const snap = await invoke('create_workspace', { name, color: pickedColor, icon: '📂' });
      applySnapshot(snap);
    };
    if (addBtn) addBtn.addEventListener('click', doAdd);
    if (nameInp) nameInp.addEventListener('keydown', (e) => { if (e.key === 'Enter') doAdd(); });
  }
  function closePop() {
    pop.remove();
    document.removeEventListener('mousedown', onDocDown, true);
    document.removeEventListener('keydown', onKeyDown, true);
    if (typeof moonSyncMenuHole === 'function') moonSyncMenuHole();
  }
  function onDocDown(e) { if (!pop.contains(e.target) && !anchorEl.contains(e.target)) closePop(); }
  function onKeyDown(e) { if (e.key === 'Escape') closePop(); }
  renderPop();
  document.body.appendChild(pop);
  const r = anchorEl.getBoundingClientRect();
  pop.style.position = 'fixed';
  pop.style.left = Math.max(6, Math.min(r.left, window.innerWidth - 280)) + 'px';
  pop.style.top = (r.bottom + 4) + 'px';
  pop.style.zIndex = '99999';
  if (typeof moonSyncMenuHole === 'function') moonSyncMenuHole();
  setTimeout(() => {
    document.addEventListener('mousedown', onDocDown, true);
    document.addEventListener('keydown', onKeyDown, true);
  }, 0);
}

window.addEventListener('unhandledrejection', (event) => {
  event.preventDefault();
  const reason = event.reason;
  const msg = reason && reason.message ? reason.message : String(reason || '');
  if (msg && typeof showToast === 'function') showToast(msg);
});
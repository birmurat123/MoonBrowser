// MoonBrowser Docked Right-Side Developer Tools Panel
// Lazy-mounted inside the main shell window: zero DOM, zero CDP domains, and zero idle overhead when closed.
(function () {
  'use strict';

  const DT_MIN_W = 280;
  const DT_MAX_W = 900;
  const DT_DEFAULT_W = 420;
  const DT_MAX_LOGS = 500;
  const DT_MAX_NET = 400;

  const dtState = {
    open: false,
    panelTab: 'elements',
    width: loadSavedWidth(),
    tabId: null,
    pickerActive: false,
    mounted: false,
    domRoot: null,
    domNodes: new Map(),
    domParent: new Map(),
    domExpanded: new Set(),
    selectedNodeId: null,
    styleSubTab: 'styles',
    domFilter: '',
    logs: [],
    logFilter: '',
    logLevel: 'all',
    errorCount: 0,
    warnCount: 0,
    cmdHistory: [],
    cmdHistIdx: -1,
    requests: new Map(),
    requestOrder: [],
    netFilter: '',
    preserveLog: false,
    selectedReqId: null,
    netDetailTab: 'headers',
    storageSubTab: 'cookies',
    storageItems: [],
  };

  function loadSavedWidth() {
    try {
      const n = parseInt(localStorage.getItem('moon_devtools_width') || '', 10);
      if (Number.isFinite(n) && n >= DT_MIN_W && n <= DT_MAX_W) return n;
    } catch (_) {}
    return DT_DEFAULT_W;
  }

  function saveWidth(w) {
    try { localStorage.setItem('moon_devtools_width', String(w)); } catch (_) {}
  }

  function t(s) {
    return typeof tr === 'function' ? tr(s) : s;
  }

  function escHtml(s) {
    return String(s == null ? '' : s)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function clampW(w) {
    const maxAllowed = Math.min(DT_MAX_W, Math.max(DT_MIN_W, Math.floor(window.innerWidth * 0.72)));
    return Math.max(DT_MIN_W, Math.min(maxAllowed, Math.round(w)));
  }

  function isWebTab() {
    if (typeof activeTab !== 'function') return true;
    const tab = activeTab();
    return Boolean(tab && tab.url && !tab.url.startsWith('moon://'));
  }

  async function cdpCall(method, params) {
    const raw = await invoke('devtools_cdp_call', {
      method,
      paramsJson: JSON.stringify(params || {}),
    });
    if (!raw || !raw.trim()) return {};
    try { return JSON.parse(raw); } catch (_) { return { raw }; }
  }

  window.moonDevToolsState = () => ({ open: dtState.open, width: dtState.open ? dtState.width : 0 });

  function syncPanelGeometry() {
    const panel = document.getElementById('devtools-panel');
    if (!panel) return;
    const topEl = document.getElementById('chrome-top');
    const topH = topEl ? Math.max(36, Math.round(topEl.getBoundingClientRect().bottom)) : 75;
    panel.style.top = topH + 'px';
    panel.style.width = dtState.width + 'px';
    if (typeof syncLayoutInsets === 'function') syncLayoutInsets(true);
  }

  async function openDevTools(panelTab = 'elements', opts = {}) {
    const nextTab = ['elements', 'console', 'network', 'storage'].includes(panelTab) ? panelTab : 'elements';
    const wasOpen = dtState.open;
    dtState.open = true;
    dtState.panelTab = nextTab;
    dtState.width = clampW(dtState.width);

    const panel = document.getElementById('devtools-panel');
    if (!panel) return;
    if (!dtState.mounted) mountPanelShell(panel);
    panel.classList.remove('hidden');
    syncPanelGeometry();
    updateHeaderUI();

    const curTab = typeof activeTab === 'function' ? activeTab() : null;
    const targetTabId = opts.tabId || (curTab ? curTab.id : null);
    dtState.tabId = targetTabId;

    if (!wasOpen) {
      await invoke('devtools_open', {
        tabId: targetTabId,
        panelTab: nextTab,
        widthPx: dtState.width,
      }).catch(() => {});
    }

    renderActiveTab();

    if (nextTab === 'elements') {
      await loadDomTree();
      if (Number.isFinite(opts.x) && Number.isFinite(opts.y)) {
        await inspectElementAt(opts.x, opts.y);
      } else if (opts.startPicker) {
        await setPickerActive(true);
      }
    } else if (nextTab === 'console') {
      setTimeout(() => {
        const inp = document.getElementById('dt-console-input');
        if (inp) inp.focus();
      }, 30);
    } else if (nextTab === 'storage') {
      await loadStorageData();
    }
  }

  async function closeDevTools() {
    if (!dtState.open) return;
    if (dtState.pickerActive) {
      dtState.pickerActive = false;
      cdpCall('Overlay.setInspectMode', { mode: 'none', highlightConfig: {} }).catch(() => {});
    }
    dtState.open = false;
    dtState.mounted = false;
    dtState.domRoot = null;
    dtState.domNodes.clear();
    dtState.domParent.clear();
    dtState.domExpanded.clear();
    dtState.selectedNodeId = null;
    dtState.selectedReqId = null;
    const panel = document.getElementById('devtools-panel');
    if (panel) {
      panel.classList.add('hidden');
      panel.innerHTML = '';
    }
    await invoke('devtools_close').catch(() => {});
    if (typeof syncLayoutInsets === 'function') syncLayoutInsets(true);
  }

  async function toggleDevTools(panelTab = 'elements', opts = {}) {
    if (dtState.open && !opts.forceOpen && (!panelTab || dtState.panelTab === panelTab) && !opts.startPicker) {
      await closeDevTools();
    } else {
      await openDevTools(panelTab || dtState.panelTab, opts);
    }
  }

  window.moonOpenDevTools = openDevTools;
  window.moonCloseDevTools = closeDevTools;
  window.moonToggleDevTools = toggleDevTools;

  function mountPanelShell(panel) {
    dtState.mounted = true;
    panel.innerHTML =
      '<div id="dt-resizer" class="dt-resizer" title="Drag to resize"></div>' +
      '<div class="dt-header">' +
        '<button id="dt-picker-btn" class="dt-icon-btn" title="' + escHtml(t('Pick an element from the page')) + '" aria-label="' + escHtml(t('Pick an element from the page')) + '">' +
          '<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">' +
            '<rect x="2" y="2" width="10" height="10" rx="1.5" stroke-dasharray="2.5 2"/>' +
            '<path d="M8.5 8.5L14 10.5L11.3 11.4L10.4 14L8.5 8.5Z" fill="currentColor" stroke="none"/>' +
          '</svg>' +
        '</button>' +
        '<div class="dt-tabs" role="tablist">' +
          '<button class="dt-tab" data-dt-tab="elements" role="tab">' + escHtml(t('Elements')) + '</button>' +
          '<button class="dt-tab" data-dt-tab="console" role="tab">' + escHtml(t('Console')) + '<span id="dt-console-badges" class="dt-badges"></span></button>' +
          '<button class="dt-tab" data-dt-tab="network" role="tab">' + escHtml(t('Network')) + '<span id="dt-net-badge" class="dt-badges"></span></button>' +
          '<button class="dt-tab" data-dt-tab="storage" role="tab">' + escHtml(t('Storage')) + '</button>' +
        '</div>' +
        '<button id="dt-close-btn" class="dt-icon-btn dt-close-btn" title="' + escHtml(t('Close Developer Tools')) + '" aria-label="' + escHtml(t('Close Developer Tools')) + '">&times;</button>' +
      '</div>' +
      '<div id="dt-body" class="dt-body"></div>';

    panel.querySelector('#dt-close-btn').addEventListener('click', () => closeDevTools());
    panel.querySelector('#dt-picker-btn').addEventListener('click', () => setPickerActive(!dtState.pickerActive));
    panel.querySelectorAll('.dt-tab').forEach((btn) => {
      btn.addEventListener('click', () => switchSubTab(btn.dataset.dtTab));
    });

    const resizer = panel.querySelector('#dt-resizer');
    resizer.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      resizer.setPointerCapture(e.pointerId);
      resizer.classList.add('dragging');
      const startX = e.clientX;
      const startW = dtState.width;
      let rafPending = false;
      let pendingW = startW;

      const onMove = (ev) => {
        const dx = startX - ev.clientX;
        pendingW = clampW(startW + dx);
        if (!rafPending) {
          rafPending = true;
          requestAnimationFrame(() => {
            rafPending = false;
            dtState.width = pendingW;
            panel.style.width = pendingW + 'px';
            invoke('devtools_resize', { widthPx: pendingW }).catch(() => {});
            if (typeof syncLayoutInsets === 'function') syncLayoutInsets(false);
          });
        }
      };
      const onUp = (ev) => {
        resizer.classList.remove('dragging');
        resizer.releasePointerCapture(ev.pointerId);
        resizer.removeEventListener('pointermove', onMove);
        resizer.removeEventListener('pointerup', onUp);
        resizer.removeEventListener('pointercancel', onUp);
        saveWidth(dtState.width);
      };
      resizer.addEventListener('pointermove', onMove);
      resizer.addEventListener('pointerup', onUp);
      resizer.addEventListener('pointercancel', onUp);
    });
  }

  function updateHeaderUI() {
    const panel = document.getElementById('devtools-panel');
    if (!panel || !dtState.mounted) return;
    panel.querySelectorAll('.dt-tab').forEach((btn) => {
      const active = btn.dataset.dtTab === dtState.panelTab;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-selected', active ? 'true' : 'false');
    });
    const pickerBtn = panel.querySelector('#dt-picker-btn');
    if (pickerBtn) pickerBtn.classList.toggle('active', dtState.pickerActive);
    updateBadges();
  }

  function updateBadges() {
    const cb = document.getElementById('dt-console-badges');
    if (cb) {
      let html = '';
      if (dtState.errorCount > 0) html += '<span class="dt-badge dt-badge-err">' + (dtState.errorCount > 99 ? '99+' : dtState.errorCount) + '</span>';
      if (dtState.warnCount > 0) html += '<span class="dt-badge dt-badge-warn">' + (dtState.warnCount > 99 ? '99+' : dtState.warnCount) + '</span>';
      cb.innerHTML = html;
    }
    const nb = document.getElementById('dt-net-badge');
    if (nb) {
      nb.innerHTML = dtState.requestOrder.length > 0
        ? '<span class="dt-badge dt-badge-neutral">' + dtState.requestOrder.length + '</span>'
        : '';
    }
  }

  async function switchSubTab(tab) {
    if (!['elements', 'console', 'network', 'storage'].includes(tab)) return;
    dtState.panelTab = tab;
    updateHeaderUI();
    renderActiveTab();
    if (tab === 'elements' && !dtState.domRoot) await loadDomTree();
    else if (tab === 'console') {
      const inp = document.getElementById('dt-console-input');
      if (inp) inp.focus();
    } else if (tab === 'storage') {
      await loadStorageData();
    }
  }

  function renderActiveTab() {
    const body = document.getElementById('dt-body');
    if (!body) return;
    if (dtState.panelTab === 'elements') renderElementsPane(body);
    else if (dtState.panelTab === 'console') renderConsolePane(body);
    else if (dtState.panelTab === 'network') renderNetworkPane(body);
    else if (dtState.panelTab === 'storage') renderStoragePane(body);
  }

  const HIGHLIGHT_CFG = {
    showInfo: true,
    showExtensionLines: false,
    contentColor: { r: 122, g: 162, b: 247, a: 0.28 },
    paddingColor: { r: 158, g: 206, b: 106, a: 0.22 },
    borderColor: { r: 192, g: 153, b: 255, a: 0.55 },
    marginColor: { r: 224, g: 175, b: 104, a: 0.22 },
  };

  async function setPickerActive(active) {
    dtState.pickerActive = Boolean(active);
    updateHeaderUI();
    if (!isWebTab()) return;
    try {
      await cdpCall('Overlay.setInspectMode', {
        mode: dtState.pickerActive ? 'searchForNode' : 'none',
        highlightConfig: dtState.pickerActive ? HIGHLIGHT_CFG : {},
      });
    } catch (_) {
      dtState.pickerActive = false;
      updateHeaderUI();
    }
  }

  // --- ELEMENTS TAB ---
  function renderElementsPane(body) {
    body.innerHTML =
      '<div class="dt-toolbar">' +
        '<input id="dt-dom-filter" class="dt-input" type="text" value="' + escHtml(dtState.domFilter) + '" placeholder="' + escHtml(t('Filter DOM nodes or CSS selector...')) + '">' +
        '<button id="dt-dom-refresh" class="dt-btn" title="' + escHtml(t('Refresh DOM')) + '">' + escHtml(t('Refresh')) + '</button>' +
      '</div>' +
      '<div class="dt-elements-split">' +
        '<div id="dt-dom-tree" class="dt-dom-tree"></div>' +
        '<div class="dt-styles-pane">' +
          '<div class="dt-subbar">' +
            '<div class="dt-subtabs">' +
              '<button class="dt-subtab ' + (dtState.styleSubTab === 'styles' ? 'active' : '') + '" data-style-tab="styles">' + escHtml(t('Styles')) + '</button>' +
              '<button class="dt-subtab ' + (dtState.styleSubTab === 'computed' ? 'active' : '') + '" data-style-tab="computed">' + escHtml(t('Computed')) + '</button>' +
              '<button class="dt-subtab ' + (dtState.styleSubTab === 'attrs' ? 'active' : '') + '" data-style-tab="attrs">' + escHtml(t('Attributes')) + '</button>' +
            '</div>' +
            '<div class="dt-subactions">' +
              '<button id="dt-copy-sel" class="dt-btn-xs">' + escHtml(t('Copy selector')) + '</button>' +
              '<button id="dt-copy-html" class="dt-btn-xs">' + escHtml(t('Copy HTML')) + '</button>' +
            '</div>' +
          '</div>' +
          '<div id="dt-styles-body" class="dt-styles-body"><div class="dt-empty">' + escHtml(t('Select an element to inspect styles')) + '</div></div>' +
        '</div>' +
      '</div>';

    const filterInp = body.querySelector('#dt-dom-filter');
    filterInp.addEventListener('input', () => {
      dtState.domFilter = filterInp.value.trim().toLowerCase();
      paintDomTree();
    });
    filterInp.addEventListener('keydown', async (e) => {
      if (e.key === 'Enter' && dtState.domFilter && dtState.domRoot) {
        try {
          const r = await cdpCall('DOM.querySelector', { nodeId: dtState.domRoot.nodeId, selector: filterInp.value.trim() });
          if (r && r.nodeId) selectDomNode(r.nodeId, true);
        } catch (_) {}
      }
    });
    body.querySelector('#dt-dom-refresh').addEventListener('click', () => loadDomTree());
    body.querySelectorAll('.dt-subtab').forEach((btn) => {
      btn.addEventListener('click', () => {
        dtState.styleSubTab = btn.dataset.styleTab;
        body.querySelectorAll('.dt-subtab').forEach((b) => b.classList.toggle('active', b === btn));
        loadSelectedNodeStyles();
      });
    });
    body.querySelector('#dt-copy-sel').addEventListener('click', () => copySelectedSelector());
    body.querySelector('#dt-copy-html').addEventListener('click', () => copySelectedOuterHtml());

    const treeEl = body.querySelector('#dt-dom-tree');
    treeEl.addEventListener('mouseleave', () => {
      if (dtState.open && !dtState.pickerActive) cdpCall('Overlay.hideHighlight', {}).catch(() => {});
    });

    paintDomTree();
    if (dtState.selectedNodeId) loadSelectedNodeStyles();
  }

  function indexDomSubtree(node, parentId) {
    if (!node || !node.nodeId) return;
    dtState.domNodes.set(node.nodeId, node);
    if (parentId != null) dtState.domParent.set(node.nodeId, parentId);
    if (Array.isArray(node.children)) {
      for (const ch of node.children) indexDomSubtree(ch, node.nodeId);
    }
  }

  async function loadDomTree() {
    if (!isWebTab()) {
      dtState.domRoot = null;
      paintDomTree();
      return;
    }
    try {
      const res = await cdpCall('DOM.getDocument', { depth: 4, pierce: false });
      if (res && res.root) {
        dtState.domRoot = res.root;
        dtState.domNodes.clear();
        dtState.domParent.clear();
        indexDomSubtree(res.root, null);
        dtState.domExpanded.add(res.root.nodeId);
        if (Array.isArray(res.root.children)) {
          for (const ch of res.root.children) {
            if (ch.nodeType === 1) {
              dtState.domExpanded.add(ch.nodeId);
              if (Array.isArray(ch.children)) {
                for (const gch of ch.children) {
                  if (gch.localName === 'body' || gch.localName === 'head') {
                    dtState.domExpanded.add(gch.nodeId);
                  }
                }
              }
            }
          }
        }
        paintDomTree();
      }
    } catch (_) {
      paintDomTree();
    }
  }

  function formatAttrPairs(attrs) {
    if (!Array.isArray(attrs) || attrs.length === 0) return '';
    let out = '';
    for (let i = 0; i + 1 < attrs.length; i += 2) {
      const val = attrs[i + 1].length > 72 ? attrs[i + 1].slice(0, 72) + '...' : attrs[i + 1];
      out += ' <span class="dt-attr-name">' + escHtml(attrs[i]) + '</span>=<span class="dt-attr-val">"' + escHtml(val) + '"</span>';
    }
    return out;
  }

  function nodeMatchesFilter(node, q) {
    if (!q) return true;
    const tag = (node.localName || node.nodeName || '').toLowerCase();
    if (tag.includes(q)) return true;
    if (node.nodeValue && node.nodeValue.toLowerCase().includes(q)) return true;
    if (Array.isArray(node.attributes)) {
      for (const a of node.attributes) {
        if (String(a).toLowerCase().includes(q)) return true;
      }
    }
    return false;
  }

  function paintDomTree() {
    const treeEl = document.getElementById('dt-dom-tree');
    if (!treeEl) return;
    if (!isWebTab()) {
      treeEl.innerHTML = '<div class="dt-empty">' + escHtml(t('Open a web page to inspect it')) + '</div>';
      return;
    }
    if (!dtState.domRoot) {
      treeEl.innerHTML = '<div class="dt-empty">Loading DOM...</div>';
      return;
    }

    const q = dtState.domFilter;
    const rows = [];

    function walk(node, depth) {
      if (!node) return;
      if (node.nodeType === 9) {
        if (Array.isArray(node.children)) {
          for (const ch of node.children) walk(ch, 0);
        }
        return;
      }
      if (node.nodeType === 3) {
        const txt = (node.nodeValue || '').trim();
        if (!txt) return;
        if (q && !nodeMatchesFilter(node, q)) return;
        const shortTxt = txt.length > 120 ? txt.slice(0, 120) + '...' : txt;
        rows.push('<div class="dt-dom-row dt-dom-text ' + (dtState.selectedNodeId === node.nodeId ? 'selected' : '') + '" data-node-id="' + node.nodeId + '" style="padding-left:' + (8 + depth * 14) + 'px"><span class="dt-text-val">"' + escHtml(shortTxt) + '"</span></div>');
        return;
      }
      if (node.nodeType === 8) {
        if (q && !nodeMatchesFilter(node, q)) return;
        const c = (node.nodeValue || '').trim().slice(0, 90);
        rows.push('<div class="dt-dom-row dt-dom-comment" data-node-id="' + node.nodeId + '" style="padding-left:' + (8 + depth * 14) + 'px">&lt;!-- ' + escHtml(c) + ' --&gt;</div>');
        return;
      }
      if (node.nodeType === 10) {
        if (q) return;
        rows.push('<div class="dt-dom-row dt-dom-doctype" style="padding-left:' + (8 + depth * 14) + 'px">&lt;!DOCTYPE ' + escHtml(node.nodeName || 'html') + '&gt;</div>');
        return;
      }
      if (node.nodeType !== 1) return;

      const tag = node.localName || node.nodeName.toLowerCase();
      const childCount = node.childNodeCount || (Array.isArray(node.children) ? node.children.length : 0);
      const hasChildren = childCount > 0;
      const expanded = dtState.domExpanded.has(node.nodeId) || Boolean(q);
      const isSelected = dtState.selectedNodeId === node.nodeId;

      if (!q || nodeMatchesFilter(node, q)) {
        const caret = hasChildren
          ? '<span class="dt-caret ' + (expanded ? 'open' : '') + '" data-toggle-node="' + node.nodeId + '">&#9656;</span>'
          : '<span class="dt-caret-spacer"></span>';
        const inlineClose = !hasChildren
          ? '<span class="dt-punct">&lt;/</span><span class="dt-tag">' + escHtml(tag) + '</span><span class="dt-punct">&gt;</span>'
          : (!expanded ? '<span class="dt-punct">...&lt;/</span><span class="dt-tag">' + escHtml(tag) + '</span><span class="dt-punct">&gt;</span>' : '');
        rows.push(
          '<div class="dt-dom-row ' + (isSelected ? 'selected' : '') + '" data-node-id="' + node.nodeId + '" style="padding-left:' + (6 + depth * 14) + 'px">' +
          caret + '<span class="dt-punct">&lt;</span><span class="dt-tag">' + escHtml(tag) + '</span>' + formatAttrPairs(node.attributes) + '<span class="dt-punct">&gt;</span>' + inlineClose +
          '</div>'
        );
      }

      if (hasChildren && expanded && Array.isArray(node.children)) {
        for (const ch of node.children) walk(ch, depth + 1);
        if (!q) {
          rows.push('<div class="dt-dom-row dt-dom-close" style="padding-left:' + (20 + depth * 14) + 'px"><span class="dt-punct">&lt;/</span><span class="dt-tag">' + escHtml(tag) + '</span><span class="dt-punct">&gt;</span></div>');
        }
      }
    }

    walk(dtState.domRoot, 0);
    treeEl.innerHTML = rows.length ? rows.join('') : '<div class="dt-empty">No matching nodes</div>';

    treeEl.querySelectorAll('.dt-caret[data-toggle-node]').forEach((el) => {
      el.addEventListener('click', async (e) => {
        e.stopPropagation();
        const nid = Number(el.dataset.toggleNode);
        await toggleExpandNode(nid);
      });
    });

    treeEl.querySelectorAll('.dt-dom-row[data-node-id]').forEach((row) => {
      const nid = Number(row.dataset.nodeId);
      row.addEventListener('click', () => selectDomNode(nid, false));
      row.addEventListener('mouseenter', () => {
        if (!dtState.pickerActive && nid) {
          cdpCall('Overlay.highlightNode', { nodeId: nid, highlightConfig: HIGHLIGHT_CFG }).catch(() => {});
        }
      });
    });
  }

  async function toggleExpandNode(nodeId) {
    if (dtState.domExpanded.has(nodeId)) {
      dtState.domExpanded.delete(nodeId);
      paintDomTree();
      return;
    }
    const node = dtState.domNodes.get(nodeId);
    dtState.domExpanded.add(nodeId);
    if (node && (!Array.isArray(node.children) || node.children.length === 0) && (node.childNodeCount || 0) > 0) {
      try {
        await cdpCall('DOM.requestChildNodes', { nodeId, depth: 2 });
        const fresh = await cdpCall('DOM.describeNode', { nodeId, depth: 2 });
        if (fresh && fresh.node && Array.isArray(fresh.node.children)) {
          node.children = fresh.node.children;
          indexDomSubtree(node, dtState.domParent.get(nodeId));
        }
      } catch (_) {}
    }
    paintDomTree();
  }

  function selectDomNode(nodeId, scrollIntoView) {
    dtState.selectedNodeId = nodeId;
    let p = dtState.domParent.get(nodeId);
    while (p != null) {
      dtState.domExpanded.add(p);
      p = dtState.domParent.get(p);
    }
    paintDomTree();
    cdpCall('Overlay.highlightNode', { nodeId, highlightConfig: HIGHLIGHT_CFG }).catch(() => {});
    if (scrollIntoView) {
      const row = document.querySelector('#dt-dom-tree .dt-dom-row[data-node-id="' + nodeId + '"]');
      if (row) row.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }
    loadSelectedNodeStyles();
  }

  async function inspectBackendNode(backendNodeId) {
    if (!backendNodeId) return;
    try {
      if (!dtState.domRoot) await loadDomTree();
      const pushed = await cdpCall('DOM.pushNodesByBackendIdsToFrontend', { backendNodeIds: [backendNodeId] });
      const nid = pushed && Array.isArray(pushed.nodeIds) ? pushed.nodeIds[0] : null;
      if (nid) {
        if (!dtState.domNodes.has(nid)) {
          await loadDomTree();
          const p2 = await cdpCall('DOM.pushNodesByBackendIdsToFrontend', { backendNodeIds: [backendNodeId] });
          const nid2 = p2 && Array.isArray(p2.nodeIds) ? p2.nodeIds[0] : nid;
          selectDomNode(nid2, true);
        } else {
          selectDomNode(nid, true);
        }
      }
    } catch (_) {}
  }

  async function inspectElementAt(x, y) {
    try {
      const r = await cdpCall('DOM.getNodeForLocation', { x: Math.round(x), y: Math.round(y), includeUserAgentShadowDOM: false });
      if (r && r.backendNodeId) await inspectBackendNode(r.backendNodeId);
    } catch (_) {}
  }

  async function loadSelectedNodeStyles() {
    const body = document.getElementById('dt-styles-body');
    if (!body) return;
    const nid = dtState.selectedNodeId;
    if (!nid) {
      body.innerHTML = '<div class="dt-empty">' + escHtml(t('Select an element to inspect styles')) + '</div>';
      return;
    }
    const node = dtState.domNodes.get(nid);

    if (dtState.styleSubTab === 'attrs') {
      const attrs = node && Array.isArray(node.attributes) ? node.attributes : [];
      if (attrs.length === 0) {
        body.innerHTML = '<div class="dt-empty">' + escHtml(t('No matching styles')) + '</div>';
        return;
      }
      let html = '<table class="dt-kv-table"><tbody>';
      for (let i = 0; i + 1 < attrs.length; i += 2) {
        html += '<tr><td class="dt-kv-k">' + escHtml(attrs[i]) + '</td><td class="dt-kv-v">' + escHtml(attrs[i + 1]) + '</td></tr>';
      }
      html += '</tbody></table>';
      body.innerHTML = html;
      return;
    }

    if (dtState.styleSubTab === 'computed') {
      try {
        const res = await cdpCall('CSS.getComputedStyleForNode', { nodeId: nid });
        const list = Array.isArray(res.computedStyle) ? res.computedStyle : [];
        const priority = new Set([
          'display', 'position', 'width', 'height', 'color', 'background-color',
          'font-family', 'font-size', 'font-weight', 'line-height',
          'margin-top', 'margin-right', 'margin-bottom', 'margin-left',
          'padding-top', 'padding-right', 'padding-bottom', 'padding-left',
          'border-radius', 'z-index', 'opacity', 'overflow', 'flex-direction', 'justify-content', 'align-items', 'gap'
        ]);
        const filtered = list.filter((p) => priority.has(p.name));
        let html = '<table class="dt-kv-table"><tbody>';
        for (const p of filtered) {
          html += '<tr><td class="dt-css-prop">' + escHtml(p.name) + '</td><td class="dt-css-val">' + escHtml(p.value) + '</td></tr>';
        }
        html += '</tbody></table>';
        body.innerHTML = filtered.length ? html : '<div class="dt-empty">' + escHtml(t('No matching styles')) + '</div>';
      } catch (_) {
        body.innerHTML = '<div class="dt-empty">' + escHtml(t('No matching styles')) + '</div>';
      }
      return;
    }

    try {
      const res = await cdpCall('CSS.getMatchedStylesForNode', { nodeId: nid });
      const blocks = [];
      if (res.inlineStyle && Array.isArray(res.inlineStyle.cssProperties) && res.inlineStyle.cssProperties.length) {
        const props = res.inlineStyle.cssProperties.filter((p) => p.name && p.value && !p.disabled);
        if (props.length) blocks.push(renderCssBlock('element.style', props));
      }
      if (Array.isArray(res.matchedCSSRules)) {
        for (let i = res.matchedCSSRules.length - 1; i >= 0; i--) {
          const rm = res.matchedCSSRules[i];
          const rule = rm && rm.rule;
          if (!rule || rule.origin === 'user-agent') continue;
          const sel = rule.selectorList && rule.selectorList.text ? rule.selectorList.text : '*';
          const props = rule.style && Array.isArray(rule.style.cssProperties)
            ? rule.style.cssProperties.filter((p) => p.name && p.value && p.range)
            : [];
          if (props.length) blocks.push(renderCssBlock(sel, props));
        }
      }
      body.innerHTML = blocks.length ? blocks.join('') : '<div class="dt-empty">' + escHtml(t('No matching styles')) + '</div>';
    } catch (_) {
      body.innerHTML = '<div class="dt-empty">' + escHtml(t('No matching styles')) + '</div>';
    }
  }

  function renderCssBlock(selector, props) {
    const lines = props.map((p) =>
      '<div class="dt-css-line"><span class="dt-css-prop">' + escHtml(p.name) + '</span>: <span class="dt-css-val">' + escHtml(p.value) + '</span>;</div>'
    ).join('');
    return '<div class="dt-css-rule"><div class="dt-css-sel">' + escHtml(selector) + ' <span class="dt-punct">{</span></div>' + lines + '<div class="dt-punct">}</div></div>';
  }

  function buildCssSelector(nodeId) {
    const parts = [];
    let cur = nodeId;
    while (cur != null) {
      const n = dtState.domNodes.get(cur);
      if (!n || n.nodeType !== 1) break;
      const tag = (n.localName || n.nodeName || '').toLowerCase();
      let idAttr = '';
      let clsAttr = '';
      if (Array.isArray(n.attributes)) {
        for (let i = 0; i + 1 < n.attributes.length; i += 2) {
          if (n.attributes[i] === 'id') idAttr = n.attributes[i + 1];
          else if (n.attributes[i] === 'class') clsAttr = n.attributes[i + 1];
        }
      }
      if (idAttr) {
        parts.unshift(tag + '#' + idAttr);
        break;
      }
      const cls = clsAttr.trim().split(/\s+/).filter(Boolean).slice(0, 2).map((c) => '.' + c).join('');
      parts.unshift(tag + cls);
      cur = dtState.domParent.get(cur);
    }
    return parts.join(' > ');
  }

  async function copySelectedSelector() {
    if (!dtState.selectedNodeId) return;
    const sel = buildCssSelector(dtState.selectedNodeId);
    if (sel && navigator.clipboard) {
      await navigator.clipboard.writeText(sel).catch(() => {});
      if (typeof showToast === 'function') showToast(t('Copied'));
    }
  }

  async function copySelectedOuterHtml() {
    if (!dtState.selectedNodeId) return;
    try {
      const r = await cdpCall('DOM.getOuterHTML', { nodeId: dtState.selectedNodeId });
      if (r && r.outerHTML && navigator.clipboard) {
        await navigator.clipboard.writeText(r.outerHTML).catch(() => {});
        if (typeof showToast === 'function') showToast(t('Copied'));
      }
    } catch (_) {}
  }

  // --- CONSOLE TAB ---
  function renderConsolePane(body) {
    body.innerHTML =
      '<div class="dt-toolbar">' +
        '<div class="dt-pills">' +
          '<button class="dt-pill ' + (dtState.logLevel === 'all' ? 'active' : '') + '" data-lvl="all">' + escHtml(t('All')) + '</button>' +
          '<button class="dt-pill ' + (dtState.logLevel === 'error' ? 'active' : '') + '" data-lvl="error">' + escHtml(t('Errors')) + '</button>' +
          '<button class="dt-pill ' + (dtState.logLevel === 'warn' ? 'active' : '') + '" data-lvl="warn">' + escHtml(t('Warnings')) + '</button>' +
          '<button class="dt-pill ' + (dtState.logLevel === 'info' ? 'active' : '') + '" data-lvl="info">' + escHtml(t('Info')) + '</button>' +
        '</div>' +
        '<input id="dt-console-filter" class="dt-input" type="text" value="' + escHtml(dtState.logFilter) + '" placeholder="' + escHtml(t('Filter console...')) + '">' +
        '<button id="dt-console-clear" class="dt-btn">' + escHtml(t('Clear')) + '</button>' +
      '</div>' +
      '<div id="dt-console-stream" class="dt-console-stream"></div>' +
      '<div class="dt-repl-bar">' +
        '<span class="dt-repl-prompt">&gt;</span>' +
        '<textarea id="dt-console-input" class="dt-repl-input" rows="1" spellcheck="false" placeholder="' + escHtml(t('Evaluate JavaScript...')) + '"></textarea>' +
      '</div>';

    body.querySelectorAll('.dt-pill').forEach((btn) => {
      btn.addEventListener('click', () => {
        dtState.logLevel = btn.dataset.lvl;
        body.querySelectorAll('.dt-pill').forEach((b) => b.classList.toggle('active', b === btn));
        paintConsoleStream();
      });
    });
    const flt = body.querySelector('#dt-console-filter');
    flt.addEventListener('input', () => {
      dtState.logFilter = flt.value.trim().toLowerCase();
      paintConsoleStream();
    });
    body.querySelector('#dt-console-clear').addEventListener('click', () => {
      dtState.logs = [];
      dtState.errorCount = 0;
      dtState.warnCount = 0;
      updateBadges();
      paintConsoleStream();
    });

    const inp = body.querySelector('#dt-console-input');
    inp.addEventListener('keydown', async (e) => {
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        const expr = inp.value.trim();
        if (!expr) return;
        inp.value = '';
        inp.style.height = 'auto';
        dtState.cmdHistory.push(expr);
        if (dtState.cmdHistory.length > 100) dtState.cmdHistory.shift();
        dtState.cmdHistIdx = dtState.cmdHistory.length;
        await evalConsoleExpression(expr);
      } else if (e.key === 'ArrowUp' && !e.shiftKey && inp.selectionStart === 0) {
        if (dtState.cmdHistIdx > 0) {
          e.preventDefault();
          dtState.cmdHistIdx--;
          inp.value = dtState.cmdHistory[dtState.cmdHistIdx] || '';
        }
      } else if (e.key === 'ArrowDown' && !e.shiftKey && inp.selectionEnd === inp.value.length) {
        if (dtState.cmdHistIdx < dtState.cmdHistory.length) {
          e.preventDefault();
          dtState.cmdHistIdx++;
          inp.value = dtState.cmdHistory[dtState.cmdHistIdx] || '';
        }
      }
    });
    inp.addEventListener('input', () => {
      inp.style.height = 'auto';
      inp.style.height = Math.min(110, inp.scrollHeight) + 'px';
    });

    paintConsoleStream();
  }

  function formatRemoteObject(obj) {
    if (!obj) return '<span class="dt-val-null">undefined</span>';
    if (obj.type === 'undefined') return '<span class="dt-val-null">undefined</span>';
    if (obj.subtype === 'null') return '<span class="dt-val-null">null</span>';
    if (obj.type === 'string') return '<span class="dt-val-str">' + escHtml(obj.value != null ? obj.value : obj.description || '') + '</span>';
    if (obj.type === 'number' || obj.type === 'bigint') return '<span class="dt-val-num">' + escHtml(obj.description != null ? obj.description : obj.value) + '</span>';
    if (obj.type === 'boolean') return '<span class="dt-val-bool">' + escHtml(String(obj.value)) + '</span>';
    if (obj.type === 'symbol') return '<span class="dt-val-str">' + escHtml(obj.description || 'Symbol()') + '</span>';
    if (obj.type === 'function') return '<span class="dt-val-fn">' + escHtml((obj.description || 'function()').slice(0, 140)) + '</span>';
    if (obj.type === 'object') {
      let summary = obj.description || obj.className || 'Object';
      if (obj.preview && Array.isArray(obj.preview.properties)) {
        const isArr = obj.subtype === 'array';
        const parts = obj.preview.properties.slice(0, 8).map((p) => {
          const v = p.type === 'string' ? '"' + p.value + '"' : (p.value != null ? p.value : p.type);
          return isArr ? v : p.name + ': ' + v;
        });
        if (obj.preview.overflow) parts.push('...');
        summary = isArr ? '[' + parts.join(', ') + ']' : (obj.className && obj.className !== 'Object' ? obj.className + ' ' : '') + '{' + parts.join(', ') + '}';
      }
      if (obj.objectId) {
        return '<span class="dt-val-obj" data-obj-id="' + escHtml(obj.objectId) + '">&#9656; ' + escHtml(summary) + '</span>';
      }
      return '<span class="dt-val-obj">' + escHtml(summary) + '</span>';
    }
    return escHtml(obj.description || String(obj.value));
  }

  function pushConsoleEntry(entry) {
    dtState.logs.push(entry);
    if (dtState.logs.length > DT_MAX_LOGS) dtState.logs.shift();
    if (entry.level === 'error') dtState.errorCount++;
    else if (entry.level === 'warn') dtState.warnCount++;
    updateBadges();
    if (dtState.open && dtState.panelTab === 'console') paintConsoleStream();
  }

  async function evalConsoleExpression(expr) {
    const ts = new Date().toLocaleTimeString([], { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' });
    pushConsoleEntry({ level: 'cmd', html: '<span class="dt-cmd-echo">&gt; ' + escHtml(expr) + '</span>', text: expr, ts, source: '' });
    if (!isWebTab()) {
      pushConsoleEntry({ level: 'warn', html: escHtml(t('Open a web page to inspect it')), text: t('Open a web page to inspect it'), ts, source: '' });
      return;
    }
    try {
      const res = await cdpCall('Runtime.evaluate', {
        expression: expr,
        includeCommandLineAPI: true,
        generatePreview: true,
        returnByValue: false,
        userGesture: true,
      });
      if (res.exceptionDetails) {
        const msg = (res.exceptionDetails.exception && res.exceptionDetails.exception.description)
          || res.exceptionDetails.text
          || 'Uncaught Exception';
        pushConsoleEntry({ level: 'error', html: '<span class="dt-val-err">' + escHtml(msg) + '</span>', text: msg, ts, source: '' });
      } else if (res.result) {
        const html = '<span class="dt-cmd-res">&lt; </span>' + formatRemoteObject(res.result);
        const txt = res.result.description || String(res.result.value ?? '');
        pushConsoleEntry({ level: 'result', html, text: txt, ts, source: '' });
      }
    } catch (err) {
      pushConsoleEntry({ level: 'error', html: escHtml(String(err)), text: String(err), ts, source: '' });
    }
  }

  function paintConsoleStream() {
    const stream = document.getElementById('dt-console-stream');
    if (!stream) return;
    const q = dtState.logFilter;
    const lvl = dtState.logLevel;
    const visible = dtState.logs.filter((entry) => {
      if (lvl === 'error' && entry.level !== 'error') return false;
      if (lvl === 'warn' && entry.level !== 'warn') return false;
      if (lvl === 'info' && !['info', 'log', 'debug', 'cmd', 'result'].includes(entry.level)) return false;
      if (q && !(entry.text || '').toLowerCase().includes(q)) return false;
      return true;
    });

    stream.innerHTML = visible.map((e) =>
      '<div class="dt-log-row dt-log-' + escHtml(e.level) + '">' +
        '<span class="dt-log-ts">' + escHtml(e.ts) + '</span>' +
        '<div class="dt-log-msg">' + e.html + '</div>' +
        (e.source ? '<span class="dt-log-src">' + escHtml(e.source) + '</span>' : '') +
      '</div>'
    ).join('');

    stream.querySelectorAll('.dt-val-obj[data-obj-id]').forEach((el) => {
      el.addEventListener('click', async () => {
        if (el.dataset.expanded === '1') {
          const next = el.nextElementSibling;
          if (next && next.classList.contains('dt-obj-props')) next.remove();
          el.dataset.expanded = '0';
          return;
        }
        el.dataset.expanded = '1';
        try {
          const r = await cdpCall('Runtime.getProperties', { objectId: el.dataset.objId, ownProperties: true, generatePreview: true });
          const props = Array.isArray(r.result) ? r.result.slice(0, 30) : [];
          const box = document.createElement('div');
          box.className = 'dt-obj-props';
          box.innerHTML = props.map((p) =>
            '<div class="dt-obj-prop"><span class="dt-css-prop">' + escHtml(p.name) + '</span>: ' + formatRemoteObject(p.value) + '</div>'
          ).join('') || '<div class="dt-obj-prop">(empty)</div>';
          el.insertAdjacentElement('afterend', box);
        } catch (_) {}
      });
    });

    stream.scrollTop = stream.scrollHeight;
  }

  // --- NETWORK TAB ---
  function renderNetworkPane(body) {
    body.innerHTML =
      '<div class="dt-toolbar">' +
        '<input id="dt-net-filter" class="dt-input" type="text" value="' + escHtml(dtState.netFilter) + '" placeholder="' + escHtml(t('Filter requests...')) + '">' +
        '<label class="dt-check"><input id="dt-net-preserve" type="checkbox" ' + (dtState.preserveLog ? 'checked' : '') + '> ' + escHtml(t('Preserve log')) + '</label>' +
        '<button id="dt-net-clear" class="dt-btn">' + escHtml(t('Clear')) + '</button>' +
      '</div>' +
      '<div class="dt-net-split">' +
        '<div id="dt-net-table-wrap" class="dt-net-table-wrap"></div>' +
        '<div id="dt-net-detail" class="dt-net-detail ' + (dtState.selectedReqId ? '' : 'hidden') + '"></div>' +
      '</div>';

    const flt = body.querySelector('#dt-net-filter');
    flt.addEventListener('input', () => {
      dtState.netFilter = flt.value.trim().toLowerCase();
      paintNetworkTable();
    });
    body.querySelector('#dt-net-preserve').addEventListener('change', (e) => {
      dtState.preserveLog = Boolean(e.target.checked);
    });
    body.querySelector('#dt-net-clear').addEventListener('click', () => {
      dtState.requests.clear();
      dtState.requestOrder = [];
      dtState.selectedReqId = null;
      updateBadges();
      paintNetworkTable();
      paintNetworkDetail();
    });

    paintNetworkTable();
    paintNetworkDetail();
  }

  function formatBytes(b) {
    if (!Number.isFinite(b) || b <= 0) return '-';
    if (b < 1024) return b + ' B';
    if (b < 1048576) return (b / 1024).toFixed(1) + ' KB';
    return (b / 1048576).toFixed(2) + ' MB';
  }

  function shortUrlName(u) {
    try {
      const parsed = new URL(u);
      const seg = parsed.pathname.split('/').filter(Boolean).pop() || parsed.hostname;
      return seg + (parsed.search ? parsed.search.slice(0, 28) : '');
    } catch (_) {
      return String(u || '').slice(0, 48);
    }
  }

  function statusClass(code, failed) {
    if (failed) return 'dt-st-err';
    if (!code) return 'dt-st-pend';
    if (code < 300) return 'dt-st-ok';
    if (code < 400) return 'dt-st-redir';
    if (code < 500) return 'dt-st-warn';
    return 'dt-st-err';
  }

  function paintNetworkTable() {
    const wrap = document.getElementById('dt-net-table-wrap');
    if (!wrap) return;
    const q = dtState.netFilter;
    const list = dtState.requestOrder
      .map((id) => dtState.requests.get(id))
      .filter((r) => r && (!q || r.url.toLowerCase().includes(q) || (r.method || '').toLowerCase().includes(q) || String(r.status || '').includes(q)));

    if (!list.length) {
      wrap.innerHTML = '<div class="dt-empty">' + escHtml(t('No network requests recorded yet')) + '</div>';
      return;
    }

    const rows = list.map((r) => {
      const stLabel = r.failed ? 'ERR' : (r.status ? String(r.status) : '...');
      const dur = r.durationMs != null ? Math.round(r.durationMs) + ' ms' : '...';
      return '<tr class="dt-net-row ' + (dtState.selectedReqId === r.id ? 'selected' : '') + '" data-req-id="' + escHtml(r.id) + '" title="' + escHtml(r.url) + '">' +
        '<td class="dt-net-name">' + escHtml(shortUrlName(r.url)) + '</td>' +
        '<td><span class="dt-status-pill ' + statusClass(r.status, r.failed) + '">' + escHtml(stLabel) + '</span></td>' +
        '<td>' + escHtml(r.method || 'GET') + '</td>' +
        '<td>' + escHtml((r.type || '').toLowerCase()) + '</td>' +
        '<td class="dt-num">' + escHtml(formatBytes(r.size)) + '</td>' +
        '<td class="dt-num">' + escHtml(dur) + '</td>' +
      '</tr>';
    }).join('');

    wrap.innerHTML = '<table class="dt-net-table"><thead><tr>' +
      '<th>' + escHtml(t('Name')) + '</th>' +
      '<th>' + escHtml(t('Status')) + '</th>' +
      '<th>' + escHtml(t('Method')) + '</th>' +
      '<th>' + escHtml(t('Type')) + '</th>' +
      '<th class="dt-num">' + escHtml(t('Size')) + '</th>' +
      '<th class="dt-num">' + escHtml(t('Time')) + '</th>' +
    '</tr></thead><tbody>' + rows + '</tbody></table>';

    wrap.querySelectorAll('.dt-net-row').forEach((trEl) => {
      trEl.addEventListener('click', () => {
        dtState.selectedReqId = trEl.dataset.reqId;
        paintNetworkTable();
        paintNetworkDetail();
      });
    });
  }

  async function paintNetworkDetail() {
    const det = document.getElementById('dt-net-detail');
    if (!det) return;
    const req = dtState.selectedReqId ? dtState.requests.get(dtState.selectedReqId) : null;
    if (!req) {
      det.classList.add('hidden');
      det.innerHTML = '';
      return;
    }
    det.classList.remove('hidden');
    det.innerHTML =
      '<div class="dt-subbar">' +
        '<div class="dt-subtabs">' +
          '<button class="dt-subtab ' + (dtState.netDetailTab === 'headers' ? 'active' : '') + '" data-nd="headers">' + escHtml(t('Headers')) + '</button>' +
          '<button class="dt-subtab ' + (dtState.netDetailTab === 'response' ? 'active' : '') + '" data-nd="response">' + escHtml(t('Response')) + '</button>' +
        '</div>' +
        '<button id="dt-nd-close" class="dt-btn-xs">&times;</button>' +
      '</div>' +
      '<div id="dt-nd-body" class="dt-nd-body"></div>';
    det.querySelector('#dt-nd-close').addEventListener('click', () => {
      dtState.selectedReqId = null;
      paintNetworkTable();
      paintNetworkDetail();
    });
    det.querySelectorAll('.dt-subtab').forEach((btn) => {
      btn.addEventListener('click', () => {
        dtState.netDetailTab = btn.dataset.nd;
        paintNetworkDetail();
      });
    });

    const nb = det.querySelector('#dt-nd-body');
    if (dtState.netDetailTab === 'headers') {
      const renderHdrs = (obj) => {
        const entries = obj ? Object.entries(obj) : [];
        if (!entries.length) return '<div class="dt-muted">-</div>';
        return '<table class="dt-kv-table"><tbody>' + entries.map(([k, v]) =>
          '<tr><td class="dt-kv-k">' + escHtml(k) + '</td><td class="dt-kv-v">' + escHtml(v) + '</td></tr>'
        ).join('') + '</tbody></table>';
      };
      nb.innerHTML =
        '<div class="dt-sec-title">' + escHtml(t('General')) + '</div>' +
        '<table class="dt-kv-table"><tbody>' +
          '<tr><td class="dt-kv-k">URL</td><td class="dt-kv-v">' + escHtml(req.url) + '</td></tr>' +
          '<tr><td class="dt-kv-k">' + escHtml(t('Method')) + '</td><td class="dt-kv-v">' + escHtml(req.method || 'GET') + '</td></tr>' +
          '<tr><td class="dt-kv-k">' + escHtml(t('Status')) + '</td><td class="dt-kv-v">' + escHtml(req.failed ? (req.errorText || 'Failed') : (req.status || 'Pending')) + '</td></tr>' +
        '</tbody></table>' +
        '<div class="dt-sec-title">' + escHtml(t('Response Headers')) + '</div>' + renderHdrs(req.responseHeaders) +
        '<div class="dt-sec-title">' + escHtml(t('Request Headers')) + '</div>' + renderHdrs(req.requestHeaders);
    } else {
      nb.innerHTML = '<div class="dt-empty">Loading response...</div>';
      try {
        const r = await cdpCall('Network.getResponseBody', { requestId: req.id });
        let txt = r.body || '';
        if (r.base64Encoded) txt = '[Base64 payload, ' + txt.length + ' chars]';
        else if (txt.length > 40000) txt = txt.slice(0, 40000) + '\n... (truncated)';
        else {
          try { txt = JSON.stringify(JSON.parse(txt), null, 2); } catch (_) {}
        }
        nb.innerHTML = '<pre class="dt-pre">' + escHtml(txt || '(empty response)') + '</pre>';
      } catch (e) {
        nb.innerHTML = '<div class="dt-empty">' + escHtml(String(e)) + '</div>';
      }
    }
  }

  // --- STORAGE TAB ---
  function renderStoragePane(body) {
    body.innerHTML =
      '<div class="dt-toolbar">' +
        '<div class="dt-pills">' +
          '<button class="dt-pill ' + (dtState.storageSubTab === 'cookies' ? 'active' : '') + '" data-st="cookies">' + escHtml(t('Cookies')) + '</button>' +
          '<button class="dt-pill ' + (dtState.storageSubTab === 'local' ? 'active' : '') + '" data-st="local">' + escHtml(t('Local Storage')) + '</button>' +
          '<button class="dt-pill ' + (dtState.storageSubTab === 'session' ? 'active' : '') + '" data-st="session">' + escHtml(t('Session Storage')) + '</button>' +
        '</div>' +
        '<button id="dt-st-refresh" class="dt-btn">' + escHtml(t('Refresh')) + '</button>' +
        '<button id="dt-st-clear" class="dt-btn dt-btn-danger">' + escHtml(t('Clear all')) + '</button>' +
      '</div>' +
      '<div id="dt-storage-body" class="dt-storage-body"></div>';

    body.querySelectorAll('.dt-pill').forEach((btn) => {
      btn.addEventListener('click', () => {
        dtState.storageSubTab = btn.dataset.st;
        body.querySelectorAll('.dt-pill').forEach((b) => b.classList.toggle('active', b === btn));
        loadStorageData();
      });
    });
    body.querySelector('#dt-st-refresh').addEventListener('click', () => loadStorageData());
    body.querySelector('#dt-st-clear').addEventListener('click', () => clearActiveStorage());

    paintStorageTable();
  }

  async function loadStorageData() {
    dtState.storageItems = [];
    if (!isWebTab()) {
      paintStorageTable();
      return;
    }
    try {
      if (dtState.storageSubTab === 'cookies') {
        const res = await cdpCall('Network.getCookies', {});
        dtState.storageItems = (res.cookies || []).map((c) => ({
          key: c.name, value: c.value, domain: c.domain, path: c.path,
        }));
      } else {
        const storeName = dtState.storageSubTab === 'local' ? 'localStorage' : 'sessionStorage';
        const res = await cdpCall('Runtime.evaluate', {
          expression: 'JSON.stringify(Object.entries(window.' + storeName + '))',
          returnByValue: true,
        });
        const parsed = res.result && res.result.value ? JSON.parse(res.result.value) : [];
        dtState.storageItems = parsed.map(([k, v]) => ({ key: k, value: v, domain: '' }));
      }
    } catch (_) {
      dtState.storageItems = [];
    }
    paintStorageTable();
  }

  async function deleteStorageItem(item) {
    try {
      if (dtState.storageSubTab === 'cookies') {
        await cdpCall('Network.deleteCookies', { name: item.key, domain: item.domain, path: item.path || '/' });
      } else {
        const storeName = dtState.storageSubTab === 'local' ? 'localStorage' : 'sessionStorage';
        await cdpCall('Runtime.evaluate', {
          expression: 'window.' + storeName + '.removeItem(' + JSON.stringify(item.key) + ')',
          returnByValue: true,
        });
      }
    } catch (_) {}
    await loadStorageData();
  }

  async function clearActiveStorage() {
    if (!isWebTab()) return;
    try {
      if (dtState.storageSubTab === 'cookies') {
        for (const item of dtState.storageItems) {
          await cdpCall('Network.deleteCookies', { name: item.key, domain: item.domain, path: item.path || '/' });
        }
      } else {
        const storeName = dtState.storageSubTab === 'local' ? 'localStorage' : 'sessionStorage';
        await cdpCall('Runtime.evaluate', { expression: 'window.' + storeName + '.clear()', returnByValue: true });
      }
    } catch (_) {}
    await loadStorageData();
  }

  function paintStorageTable() {
    const el = document.getElementById('dt-storage-body');
    if (!el) return;
    if (!isWebTab()) {
      el.innerHTML = '<div class="dt-empty">' + escHtml(t('Open a web page to inspect it')) + '</div>';
      return;
    }
    if (!dtState.storageItems.length) {
      el.innerHTML = '<div class="dt-empty">' + escHtml(t('No items stored for this page')) + '</div>';
      return;
    }
    const isCookies = dtState.storageSubTab === 'cookies';
    const rows = dtState.storageItems.map((it, idx) =>
      '<tr>' +
        '<td class="dt-kv-k">' + escHtml(it.key) + '</td>' +
        '<td class="dt-kv-v">' + escHtml(it.value.length > 180 ? it.value.slice(0, 180) + '...' : it.value) + '</td>' +
        (isCookies ? '<td class="dt-muted">' + escHtml(it.domain) + '</td>' : '') +
        '<td style="width:28px;text-align:right"><button class="dt-btn-xs dt-st-del" data-idx="' + idx + '" title="Delete">&times;</button></td>' +
      '</tr>'
    ).join('');
    el.innerHTML = '<table class="dt-net-table"><thead><tr>' +
      '<th>' + escHtml(t('Key')) + '</th>' +
      '<th>' + escHtml(t('Value')) + '</th>' +
      (isCookies ? '<th>' + escHtml(t('Domain')) + '</th>' : '') +
      '<th></th>' +
    '</tr></thead><tbody>' + rows + '</tbody></table>';
    el.querySelectorAll('.dt-st-del').forEach((btn) => {
      btn.addEventListener('click', () => {
        const it = dtState.storageItems[Number(btn.dataset.idx)];
        if (it) deleteStorageItem(it);
      });
    });
  }

  // --- CDP EVENT ROUTER (active ONLY while DevTools is open) ---
  function handleCdpEvent(payload) {
    if (!dtState.open || !payload) return;
    const { method, params } = payload;
    const p = params || {};
    const ts = new Date().toLocaleTimeString([], { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' });

    if (method === 'Runtime.consoleAPICalled') {
      const kind = p.type || 'log';
      if (kind === 'clear') {
        dtState.logs = [];
        dtState.errorCount = 0;
        dtState.warnCount = 0;
        updateBadges();
        if (dtState.panelTab === 'console') paintConsoleStream();
        return;
      }
      const level = kind === 'error' || kind === 'assert' ? 'error' : (kind === 'warning' || kind === 'warn' ? 'warn' : (kind === 'info' ? 'info' : 'log'));
      const args = Array.isArray(p.args) ? p.args : [];
      const html = args.map(formatRemoteObject).join(' ');
      const text = args.map((a) => a.description || String(a.value ?? '')).join(' ');
      let source = '';
      if (p.stackTrace && Array.isArray(p.stackTrace.callFrames) && p.stackTrace.callFrames[0]) {
        const f = p.stackTrace.callFrames[0];
        const file = f.url ? shortUrlName(f.url) : 'vm';
        source = file + ':' + ((f.lineNumber || 0) + 1);
      }
      pushConsoleEntry({ level, html, text, ts, source });
      return;
    }

    if (method === 'Runtime.exceptionThrown') {
      const d = p.exceptionDetails || {};
      const msg = (d.exception && d.exception.description) || d.text || 'Uncaught Exception';
      const src = d.url ? shortUrlName(d.url) + ':' + ((d.lineNumber || 0) + 1) : '';
      pushConsoleEntry({ level: 'error', html: '<span class="dt-val-err">' + escHtml(msg) + '</span>', text: msg, ts, source: src });
      return;
    }

    if (method === 'Log.entryAdded') {
      const e = p.entry || {};
      const level = e.level === 'error' ? 'error' : (e.level === 'warning' ? 'warn' : 'info');
      const src = e.url ? shortUrlName(e.url) + ':' + (e.lineNumber || 0) : (e.source || '');
      pushConsoleEntry({ level, html: escHtml(e.text || ''), text: e.text || '', ts, source: src });
      return;
    }

    if (method === 'Network.requestWillBeSent') {
      const id = p.requestId;
      if (!id) return;
      if (p.type === 'Document' && !dtState.preserveLog && p.frameId && p.documentURL === (p.request && p.request.url)) {
        dtState.requests.clear();
        dtState.requestOrder = [];
        dtState.selectedReqId = null;
      }
      if (!dtState.requests.has(id)) {
        dtState.requestOrder.push(id);
        if (dtState.requestOrder.length > DT_MAX_NET) {
          const old = dtState.requestOrder.shift();
          dtState.requests.delete(old);
        }
      }
      dtState.requests.set(id, {
        id,
        url: (p.request && p.request.url) || '',
        method: (p.request && p.request.method) || 'GET',
        type: p.type || 'Other',
        requestHeaders: (p.request && p.request.headers) || {},
        responseHeaders: {},
        status: 0,
        size: 0,
        startTs: p.timestamp || 0,
        durationMs: null,
        failed: false,
        errorText: '',
      });
      updateBadges();
      if (dtState.panelTab === 'network') paintNetworkTable();
      return;
    }

    if (method === 'Network.responseReceived') {
      const req = dtState.requests.get(p.requestId);
      if (req && p.response) {
        req.status = p.response.status || 0;
        req.responseHeaders = p.response.headers || {};
        if (p.type) req.type = p.type;
        if (dtState.panelTab === 'network') paintNetworkTable();
      }
      return;
    }

    if (method === 'Network.loadingFinished') {
      const req = dtState.requests.get(p.requestId);
      if (req) {
        req.size = p.encodedDataLength || req.size;
        if (p.timestamp && req.startTs) req.durationMs = Math.max(0, (p.timestamp - req.startTs) * 1000);
        if (dtState.panelTab === 'network') paintNetworkTable();
      }
      return;
    }

    if (method === 'Network.loadingFailed') {
      const req = dtState.requests.get(p.requestId);
      if (req) {
        req.failed = true;
        req.errorText = p.errorText || 'Failed';
        if (p.timestamp && req.startTs) req.durationMs = Math.max(0, (p.timestamp - req.startTs) * 1000);
        if (dtState.panelTab === 'network') paintNetworkTable();
      }
      return;
    }

    if (method === 'Overlay.inspectNodeRequested') {
      setPickerActive(false);
      if (dtState.panelTab !== 'elements') {
        dtState.panelTab = 'elements';
        updateHeaderUI();
        renderActiveTab();
      }
      if (p.backendNodeId) inspectBackendNode(p.backendNodeId);
      return;
    }

    if (method === 'DOM.documentUpdated') {
      dtState.domRoot = null;
      dtState.selectedNodeId = null;
      if (dtState.panelTab === 'elements') loadDomTree();
    }
  }

  async function bindDevToolsEvents() {
    try {
      await listen('devtools-open-request', (ev) => {
        const p = ev.payload || {};
        openDevTools(p.panel_tab || 'elements', {
          tabId: p.tab_id || null,
          x: typeof p.x === 'number' ? p.x : undefined,
          y: typeof p.y === 'number' ? p.y : undefined,
          forceOpen: true,
        });
      });
      await listen('devtools-cdp-event', (ev) => handleCdpEvent(ev.payload));
      await listen('devtools-tab-changed', (ev) => {
        if (!dtState.open) return;
        const p = ev.payload || {};
        dtState.tabId = p.tab_id || null;
        dtState.domRoot = null;
        dtState.selectedNodeId = null;
        if (!dtState.preserveLog) {
          dtState.requests.clear();
          dtState.requestOrder = [];
          dtState.selectedReqId = null;
        }
        updateBadges();
        if (dtState.panelTab === 'elements') loadDomTree();
        else if (dtState.panelTab === 'network') { paintNetworkTable(); paintNetworkDetail(); }
        else if (dtState.panelTab === 'storage') loadStorageData();
      });
    } catch (_) {}
  }

  window.addEventListener('resize', () => {
    if (dtState.open) {
      dtState.width = clampW(dtState.width);
      syncPanelGeometry();
      invoke('devtools_resize', { widthPx: dtState.width }).catch(() => {});
    }
  });

  bindDevToolsEvents();
})();
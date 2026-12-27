import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const langs = ['tr', 'es', 'ja', 'zh', 'hi', 'de', 'fr', 'pt', 'ru', 'ko', 'it'];
const required = [
  'EasyPrivacy',
  'Privacy & Malware Filter Lists',
  'Dims the page around video players on demand; click or press Esc to restore.',
  'Adds a volume boost pill in the address bar; attaches Web Audio only above 100%.',
  'Automatically mutes background tabs when switching or playing foreground audio.',
  'Adds a clean dark article Reader Mode toggle in the address bar.',
  'Formats raw JSON pages into a dark collapsible tree with Copy JSON.',
  'Adds a quick address-bar & command-palette action to copy readable page Markdown.',
  'Turn off for instant transitions with zero animation overhead.',
  'Fit more tabs on screen with tighter padding.',
  'Pages are translated on this device first; nothing leaves your computer unless enabled.',
  'Reopens previous tabs asleep so startup stays instant.',
  'Stops deceptive popunder windows and unwanted ad redirects.',
  'Removes video ad overlays and skips ad breaks automatically.',
  'Blocks known phishing domains, malicious links, and revoked certificates.',
  'Displays speaker/mute buttons on tabs playing sound.',
  'Shows a pop-out PiP button when hovering over HTML5 videos.',
  'Detects login forms to offer autofill from your local encrypted Vault.',
];

function loadDict(lang) {
  const src = fs.readFileSync(path.join(root, 'src/locales', `${lang}.js`), 'utf8');
  const dict = {};
  const re = /"((?:\\.|[^"\\])*)"\s*:\s*"((?:\\.|[^"\\])*)"/g;
  let m;
  while ((m = re.exec(src))) dict[m[1].replace(/\\"/g, '"')] = m[2];
  return dict;
}

test('all 11 locale files contain the 18 settings strings and share one key set', () => {
  const baseline = Object.keys(loadDict('tr')).sort();
  assert.ok(baseline.length >= 700);
  for (const lang of langs) {
    const dict = loadDict(lang);
    for (const key of required) {
      assert.ok(dict[key] && dict[key].trim(), `${lang} missing ${key}`);
    }
    assert.deepEqual(Object.keys(dict).sort(), baseline, `${lang} key set`);
  }
});

test('wave 2 history and find strings are translated', () => {
  for (const lang of langs) {
    const dict = loadDict(lang);
    for (const key of ['Recently closed', 'Recently Closed Tabs', 'Find Next', 'Filter history...']) {
      assert.ok(dict[key] && dict[key].trim(), `${lang} missing ${key}`);
    }
  }
});

test('vault export accepts the .moonvault extension used by the save dialog', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  const rust = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');
  assert.match(app, /extensions: \['moonvault'\]/);
  assert.match(rust, /"json", "vault", "moonvault"/);
});

test('tab strip rebuild is skipped when the visible tab signature is unchanged', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(app, /function tabStripKey\(/);
  assert.match(app, /if \(stripKey !== lastTabStripKey\)/);
});

test('Escape closes security overlays and palette arrows only move the selection', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(app, /btn-https-back/);
  assert.match(app, /btn-safeguard-back/);
  assert.match(app, /function movePaletteSelection\(/);
  assert.match(app, /movePaletteSelection\(1\)/);
});

test('history filter tolerates missing titles and failed actions are surfaced', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(app, /String\(h && h\.title \|\| ''\)/);
  assert.match(app, /unhandledrejection/);
});

test('address suggestions rank prefix matches and skip duplicate urls', async () => {
  const src = fs.readFileSync(path.join(root, 'src/suggest.js'), 'utf8');
  const ctx = {};
  ctx.window = ctx;
  ctx.globalThis = ctx;
  const vm = await import('node:vm');
  vm.runInNewContext(src, ctx);
  const hits = ctx.moonRankOmnibox('moon', {
    tabs: [{ id: 't1', title: 'Moon docs', url: 'https://docs.example/moon' }],
    bookmarks: [{ title: 'Moon home', url: 'https://moon.example/' }],
    history: [
      { title: 'Other', url: 'https://moon.example/' },
      { title: 'Late moon note', url: 'https://notes.example/late' },
    ],
    limit: 8,
  });
  assert.equal(hits[0].kind, 'tab');
  assert.equal(hits[0].tabId, 't1');
  assert.equal(hits.filter(h => h.url === 'https://moon.example/').length, 1);
  assert.ok(hits.some(h => h.kind === 'bookmark'));
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(app, /Open or Search/);
  assert.match(app, /paletteItems\.push\(searchItem\)/);
  assert.match(app, /omnibox-suggest/);
});

test('tab menu can close other tabs and interrupted downloads can be retried', () => {
  const menus = fs.readFileSync(path.join(root, 'src/menus.js'), 'utf8');
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(menus, /Close Other Tabs/);
  assert.match(menus, /Close Tabs to the Right/);
  assert.match(app, /close_other_tabs/);
  assert.match(app, /close_tabs_to_the_right/);
  assert.match(app, /retry_download/);
});

test('wave 9 tab and download strings are translated in every locale', () => {
  const keys = ['Close Other Tabs', 'Close Tabs to the Right', 'Retry download', 'Address suggestions', 'Open or Search', 'Navigate in active tab'];
  for (const lang of langs) {
    const dict = loadDict(lang);
    for (const key of keys) {
      assert.ok(dict[key] && dict[key].trim(), `${lang} missing ${key}`);
      assert.notEqual(dict[key], key, `${lang} left ${key} in English`);
    }
  }
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(app, /tr\('Retry download'\)/);
  assert.match(app, /tr\('Open or Search'\)/);
});

test('settings selects stay readable and blocked HTTP back returns to a real page', () => {
  const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(css, /color-scheme:\s*dark/);
  assert.match(css, /select option/);
  assert.match(app, /lastUpdateCheck && lastUpdateCheck\.asset_url/);
  assert.match(app, /cur && cur\.can_go_back/);
  assert.match(app, /navigate', \{ input: 'moon:\/\/newtab' \}/);
});

test('library open mode, shortcut addresses, and list filters', async () => {
  const src = fs.readFileSync(path.join(root, 'src/suggest.js'), 'utf8');
  const ctx = {};
  ctx.window = ctx;
  ctx.globalThis = ctx;
  const vm = await import('node:vm');
  vm.runInNewContext(src, ctx);
  assert.equal(ctx.moonOpenMode({ button: 0 }, true), 'here');
  assert.equal(ctx.moonOpenMode({ button: 1 }, true), 'bg');
  assert.equal(ctx.moonOpenMode({ button: 0, ctrlKey: true }, true), 'bg');
  assert.equal(ctx.moonOpenMode({ button: 1 }, false), 'new');
  assert.equal(ctx.moonShortcutAddressOk(''), false);
  assert.equal(ctx.moonShortcutAddressOk('javascript:alert(1)'), false);
  assert.equal(ctx.moonShortcutAddressOk('example.com'), true);
  const rows = ctx.moonFilterLibrary([
    { title: 'Moon docs', url: 'https://docs.example/moon', folder: 'Work' },
    { title: 'News', url: 'https://news.example/', folder: '' },
    null,
  ], 'work');
  assert.equal(rows.length, 1);
  assert.equal(rows[0].title, 'Moon docs');
});

test('history, bookmarks, and new-tab shortcuts support keyboard and background open', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  const features = fs.readFileSync(path.join(root, 'src/features.js'), 'utf8');
  assert.match(app, /moonOpenMode/);
  assert.match(app, /No matching history/);
  assert.match(app, /Clear history\?/);
  assert.match(app, /ntpGridKey/);
  assert.match(app, /moonShortcutAddressOk/);
  assert.match(features, /moonBindLibraryKeys/);
  assert.match(features, /moonOpenMode\(e/);
});

test('wave 11 browsing strings are translated in every locale', () => {
  const keys = ['No history entries.', 'No matching history.', 'Clear history?', 'No matching bookmarks.', 'Enter a shortcut address', 'Vertical tabs enabled', 'Horizontal tabs enabled'];
  for (const lang of langs) {
    const dict = loadDict(lang);
    for (const key of keys) {
      assert.ok(dict[key] && dict[key].trim(), `${lang} missing ${key}`);
      assert.notEqual(dict[key], key, `${lang} left ${key} in English`);
    }
  }
});

test('collapsed groups keep the split partner visible and Moon Control stops polling when closed', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');
  assert.match(app, /t\.id !== snapshot\.secondary_tab_id/);
  assert.match(app, /function stopControlPolling\(/);
  assert.match(app, /if \(openPanel !== 'control'\)/);
  assert.match(app, /tr\('Moon Control'\)/);
  assert.match(app, /lastReaperKey/);
  assert.match(css, /\.vtab-item\.split-partner/);
  assert.match(css, /#vrail-tabs \.group-pill/);
  const menus = fs.readFileSync(path.join(root, 'src/menus.js'), 'utf8');
  assert.match(menus, /if \(Array\.isArray\(it\.sub\)\) next\.sub = wrap\(it\.sub\)/);
  assert.match(menus, /queueMicrotask\(\(\) => resolve\(chosen\)\)/);
  assert.match(app, /moonAskOpen/);
  assert.match(app, /function moonAskText\(/);
  assert.match(app, /rename_tab_group/);
  assert.match(app, /function visibleTabCycle\(/);
  assert.match(app, /if \(openPanel !== 'control'\) return;/);
  assert.match(app, /placeChromeToast/);
  const features = fs.readFileSync(path.join(root, 'src/features.js'), 'utf8');
  assert.match(features, /function placeChromeToast\(/);
  assert.match(css, /#action-toast \{[\s\S]*top:\s*72px/);
});

test('wave 12 control and layout strings are translated in every locale', () => {
  const keys = ['Moon Control', 'Private RAM (MB)', 'Tab Reaper (Live Tabs)', 'No active web tabs running.', 'Sleep All Inactive Tabs Now', 'Rename tab group', 'Rename tab group:', 'Expand tab group', 'Collapse tab group'];
  for (const lang of langs) {
    const dict = loadDict(lang);
    for (const key of keys) {
      assert.ok(dict[key] && dict[key].trim(), `${lang} missing ${key}`);
      assert.notEqual(dict[key], key, `${lang} left ${key} in English`);
    }
  }
});

test('wave 13 vault, profile, and ghost expansions are wired', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  const html = fs.readFileSync(path.join(root, 'src/index.html'), 'utf8');
  const rust = fs.readFileSync(path.join(root, 'src-tauri/src/scripts.rs'), 'utf8');
  assert.match(app, /e\.notes \|\| ''/);
  assert.match(app, /No saved logins yet\./);
  assert.match(app, /btn-ve-show/);
  assert.match(app, /Delete\?/);
  assert.match(app, /retry_ghost_window/);
  assert.match(app, /Reset Profiles to Minimal/);
  assert.match(html, /btn-ghost-retry/);
  assert.match(rust, /moon-reader-progress/);
  assert.match(rust, /curTheme/);
});

test('wave 13 strings are translated in every locale', () => {
  const keys = ['Password Vault', 'Search saved logins...', 'No saved logins yet.', 'No saved passwords match.', 'Retry Ghost Window', 'Open Profiles', 'Reset Profiles to Minimal', 'Profiles reset to Minimal'];
  for (const lang of langs) {
    const dict = loadDict(lang);
    for (const key of keys) {
      assert.ok(dict[key] && dict[key].trim(), `${lang} missing ${key}`);
      assert.notEqual(dict[key], key, `${lang} left ${key} in English`);
    }
  }
});

test('settings switches call tr() for labels that used to fall back to English', () => {
  const app = fs.readFileSync(path.join(root, 'src/app.js'), 'utf8');
  assert.match(app, /sw\('set-easyprivacy', 'EasyPrivacy'/);
  assert.match(app, /sw\('set-priv-lists', 'Privacy & Malware Filter Lists'/);
  assert.match(app, /tr\('Settings files never contain passwords, history or cookies.'\)/);
});
